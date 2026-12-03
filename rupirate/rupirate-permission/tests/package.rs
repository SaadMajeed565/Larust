use laravel::testing::MakesConsoleRequests;
use laravel::Application;
use rupirate_permission::{PermissionServiceProvider, Permissions};

/// Minimal test application: testing env, in-memory SQLite, and the
/// permission provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .refresh_database()
        .with_providers(|providers| {
            providers.add(PermissionServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn roles_and_permissions_round_trip(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    let role = permissions.create_role("editor", None).await.unwrap();
    assert_eq!(role.name, "editor");
    assert_eq!(role.guard_name, "web");

    // Creating the same role again returns the existing one.
    let again = permissions.create_role("editor", None).await.unwrap();
    assert_eq!(again.id, role.id);

    let permission = permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    assert_eq!(permission.name, "edit posts");
    assert_eq!(permissions.roles().await.unwrap().len(), 1);
    assert_eq!(permissions.permissions().await.unwrap().len(), 1);
}

#[laravel::test(app = create)]
async fn give_and_check_roles(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.give_role("user", 1, "editor").await.unwrap();
    permissions.give_role("user", 1, "admin").await.unwrap();

    assert!(permissions.has_role("user", 1, "editor").await.unwrap());
    assert!(permissions
        .has_any_role("user", 1, &["admin", "other"])
        .await
        .unwrap());
    assert!(permissions
        .has_all_roles("user", 1, &["editor", "admin"])
        .await
        .unwrap());
    assert!(!permissions
        .has_all_roles("user", 1, &["editor", "missing"])
        .await
        .unwrap());
    assert!(!permissions.has_role("user", 2, "editor").await.unwrap());

    let roles = permissions.roles_of("user", 1).await.unwrap();
    assert_eq!(roles.len(), 2);

    permissions.revoke_role("user", 1, "admin").await.unwrap();
    assert!(!permissions.has_role("user", 1, "admin").await.unwrap());

    permissions
        .sync_roles("user", 1, &["viewer"])
        .await
        .unwrap();
    assert!(permissions.has_role("user", 1, "viewer").await.unwrap());
    assert!(!permissions.has_role("user", 1, "editor").await.unwrap());
}

#[laravel::test(app = create)]
async fn permissions_direct_and_via_roles(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .assign_permission_to_role("editor", "edit posts")
        .await
        .unwrap();
    permissions.give_role("user", 1, "editor").await.unwrap();

    // Inherited through the role.
    assert!(permissions
        .has_permission("user", 1, "edit posts")
        .await
        .unwrap());
    assert!(permissions.can("user", 1, "edit posts").await.unwrap());

    // Direct permission.
    permissions
        .give_permission("user", 1, "delete posts")
        .await
        .unwrap();
    assert!(permissions
        .has_permission("user", 1, "delete posts")
        .await
        .unwrap());
    assert!(permissions
        .has_any_permission("user", 1, &["nope", "delete posts"])
        .await
        .unwrap());

    let all = permissions.permissions_of("user", 1).await.unwrap();
    assert_eq!(all.len(), 2);

    // Revoking the role permission removes the inherited permission.
    permissions
        .revoke_permission_from_role("editor", "edit posts")
        .await
        .unwrap();
    assert!(!permissions
        .has_permission("user", 1, "edit posts")
        .await
        .unwrap());
    assert!(permissions
        .has_permission("user", 1, "delete posts")
        .await
        .unwrap());

    permissions.sync_permissions("user", 1, &[]).await.unwrap();
    assert!(!permissions
        .has_permission("user", 1, "delete posts")
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn commands_create_and_reset(app: Application) {
    app.command("permission:create-role moderator")
        .await
        .assert_successful();
    app.command("permission:create-permission \"publish posts\"")
        .await
        .assert_successful();
    app.command("permission:cache-reset")
        .await
        .assert_successful();

    let permissions = app.resolve::<Permissions>().await;
    assert!(permissions
        .find_role("moderator", "web")
        .await
        .unwrap()
        .is_some());
    assert!(permissions
        .find_permission("publish posts", "web")
        .await
        .unwrap()
        .is_some());
}

#[laravel::test(app = create)]
async fn revoke_permission_removes_direct_permission(app: Application) {
    // QA Phase 5 (mutation): kills the mutant that replaces
    // `revoke_permission` with `Ok(())`.
    let permissions = app.resolve::<Permissions>().await;
    permissions.give_permission("user", 1, "delete posts").await.unwrap();
    assert!(permissions.has_permission("user", 1, "delete posts").await.unwrap());
    permissions.revoke_permission("user", 1, "delete posts").await.unwrap();
    assert!(!permissions.has_permission("user", 1, "delete posts").await.unwrap());
}

#[laravel::test(app = create)]
async fn has_any_role_is_false_without_matching_roles(app: Application) {
    // QA Phase 5 (mutation): kills the mutant that replaces
    // `has_any_role` with `Ok(true)`.
    let permissions = app.resolve::<Permissions>().await;
    assert!(!permissions.has_any_role("user", 1, &["admin", "editor"]).await.unwrap());
    permissions.give_role("user", 1, "viewer").await.unwrap();
    assert!(!permissions.has_any_role("user", 1, &["admin", "editor"]).await.unwrap());
    assert!(permissions.has_any_role("user", 1, &["viewer", "admin"]).await.unwrap());
}

#[laravel::test(app = create)]
async fn can_is_false_without_the_permission(app: Application) {
    // QA Phase 5 (mutation): kills the mutant that replaces
    // `can` with `Ok(true)`.
    let permissions = app.resolve::<Permissions>().await;
    assert!(!permissions.can("user", 1, "edit posts").await.unwrap());
    permissions.give_permission("user", 1, "edit posts").await.unwrap();
    assert!(permissions.can("user", 1, "edit posts").await.unwrap());
}

#[laravel::test(app = create)]
async fn created_timestamps_are_real_times_not_defaults(app: Application) {
    // QA Phase 5 (mutation): kills the mutant that replaces
    // `Permissions::now` with `Default::default()` (the Unix epoch).
    let permissions = app.resolve::<Permissions>().await;
    let role = permissions.create_role("editor", None).await.unwrap();
    assert_ne!(role.created_at, laravel::time::Timestamp::default());
    assert_ne!(role.updated_at, laravel::time::Timestamp::default());
    let permission = permissions.create_permission("edit posts", None).await.unwrap();
    assert_ne!(permission.created_at, laravel::time::Timestamp::default());
}

#[laravel::test(app = create)]
async fn cache_reset_clears_stale_permissions(app: Application) {
    // QA Phase 5 (mutation): kills the mutant that replaces the
    // `permission:cache-reset` command body with `Ok(())`.
    use laravel::db;
    let permissions = app.resolve::<Permissions>().await;
    permissions.give_permission("user", 1, "delete posts").await.unwrap();
    assert!(permissions.has_permission("user", 1, "delete posts").await.unwrap());
    // Delete behind the service's back so its in-memory cache goes stale.
    let model_type = "user";
    let model_id: i64 = 1;
    db::query!("DELETE FROM model_has_permissions WHERE model_type = {model_type} AND model_id = {model_id}")
        .delete()
        .await
        .unwrap();
    // Still true: the service is reading its (stale) cache.
    assert!(permissions.has_permission("user", 1, "delete posts").await.unwrap());
    app.command("permission:cache-reset").await.assert_successful();
    assert!(!permissions.has_permission("user", 1, "delete posts").await.unwrap());
}

#[laravel::test(app = create)]
async fn has_any_permission_is_false_without_matching_permissions(app: Application) {
    // QA Phase 5 (mutation): kills the mutant that replaces
    // `has_any_permission` with `Ok(true)`. (The cache-reset test in
    // this file also kills the `forget_cached_permissions` -> () mutant,
    // since the command clears the cache through that method.)
    let permissions = app.resolve::<Permissions>().await;
    assert!(!permissions.has_any_permission("user", 1, &["edit posts", "delete posts"]).await.unwrap());
    permissions.give_permission("user", 1, "view posts").await.unwrap();
    assert!(!permissions.has_any_permission("user", 1, &["edit posts", "delete posts"]).await.unwrap());
    assert!(permissions.has_any_permission("user", 1, &["view posts", "edit posts"]).await.unwrap());
}
