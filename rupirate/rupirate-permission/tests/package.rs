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

/// Same as [`create`], but auto-creates missing roles/permissions on assign
/// (the old convenience behaviour, opt-in via config).
fn create_with_auto() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("PERMISSION_CREATE_ON_ASSIGN", "true")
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
    permissions.create_role("editor", None).await.unwrap();
    permissions.create_role("admin", None).await.unwrap();
    permissions.create_role("viewer", None).await.unwrap();

    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();
    permissions
        .give_role("user", 1, "admin", None)
        .await
        .unwrap();

    assert!(permissions
        .has_role("user", 1, "editor", None)
        .await
        .unwrap());
    assert!(permissions
        .has_any_role("user", 1, &["admin", "other"], None)
        .await
        .unwrap());
    assert!(permissions
        .has_all_roles("user", 1, &["editor", "admin"], None)
        .await
        .unwrap());
    assert!(!permissions
        .has_all_roles("user", 1, &["editor", "missing"], None)
        .await
        .unwrap());
    // An empty required list denies: a check with no required roles
    // must not pass.
    assert!(!permissions
        .has_all_roles("user", 1, &[], None)
        .await
        .unwrap());
    assert!(!permissions
        .has_all_permissions("user", 1, &[], None)
        .await
        .unwrap());
    assert!(!permissions
        .has_role("user", 2, "editor", None)
        .await
        .unwrap());

    let roles = permissions.roles_of("user", 1, None).await.unwrap();
    assert_eq!(roles.len(), 2);

    permissions
        .revoke_role("user", 1, "admin", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_role("user", 1, "admin", None)
        .await
        .unwrap());

    permissions
        .sync_roles("user", 1, &["viewer"], None)
        .await
        .unwrap();
    assert!(permissions
        .has_role("user", 1, "viewer", None)
        .await
        .unwrap());
    assert!(!permissions
        .has_role("user", 1, "editor", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn permissions_direct_and_via_roles(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    permissions
        .create_permission("delete posts", None)
        .await
        .unwrap();

    permissions
        .assign_permission_to_role("editor", "edit posts", None)
        .await
        .unwrap();
    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();

    // Inherited through the role.
    assert!(permissions
        .has_permission("user", 1, "edit posts", None)
        .await
        .unwrap());
    assert!(permissions
        .can("user", 1, "edit posts", None)
        .await
        .unwrap());
    assert!(!permissions
        .has_direct_permission("user", 1, "edit posts", None)
        .await
        .unwrap());

    // Direct permission.
    permissions
        .give_permission("user", 1, "delete posts", None)
        .await
        .unwrap();
    assert!(permissions
        .has_permission("user", 1, "delete posts", None)
        .await
        .unwrap());
    assert!(permissions
        .has_direct_permission("user", 1, "delete posts", None)
        .await
        .unwrap());
    assert!(permissions
        .has_any_permission("user", 1, &["nope", "delete posts"], None)
        .await
        .unwrap());
    assert!(permissions
        .has_all_permissions("user", 1, &["edit posts", "delete posts"], None)
        .await
        .unwrap());

    let all = permissions.permissions_of("user", 1, None).await.unwrap();
    assert_eq!(all.len(), 2);

    // Revoking the role permission removes the inherited permission.
    permissions
        .revoke_permission_from_role("editor", "edit posts", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_permission("user", 1, "edit posts", None)
        .await
        .unwrap());
    assert!(permissions
        .has_permission("user", 1, "delete posts", None)
        .await
        .unwrap());

    permissions
        .sync_permissions("user", 1, &[], None)
        .await
        .unwrap();
    assert!(!permissions
        .has_permission("user", 1, "delete posts", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn guards_keep_roles_and_permissions_isolated(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("admin", Some("web")).await.unwrap();
    permissions.create_role("admin", Some("api")).await.unwrap();
    permissions
        .create_permission("edit posts", Some("web"))
        .await
        .unwrap();
    permissions
        .create_permission("edit posts", Some("api"))
        .await
        .unwrap();

    permissions
        .give_role("user", 1, "admin", Some("web"))
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "edit posts", Some("api"))
        .await
        .unwrap();

    assert!(permissions
        .has_role("user", 1, "admin", Some("web"))
        .await
        .unwrap());
    assert!(!permissions
        .has_role("user", 1, "admin", Some("api"))
        .await
        .unwrap());
    assert!(permissions
        .has_permission("user", 1, "edit posts", Some("api"))
        .await
        .unwrap());
    assert!(!permissions
        .has_permission("user", 1, "edit posts", Some("web"))
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn missing_role_on_assign_errors_by_default(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    let err = permissions
        .give_role("user", 1, "admn", None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");
    assert_eq!(permissions.roles().await.unwrap().len(), 0);
}

#[laravel::test(app = create_with_auto)]
async fn create_on_assign_can_be_opted_in(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();
    assert!(permissions
        .has_role("user", 1, "editor", None)
        .await
        .unwrap());
    assert_eq!(permissions.roles().await.unwrap().len(), 1);
}

#[laravel::test(app = create)]
async fn delete_role_cascades_pivots(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    permissions
        .assign_permission_to_role("editor", "edit posts", None)
        .await
        .unwrap();
    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();

    assert!(permissions.delete_role("editor", None).await.unwrap());
    assert!(!permissions
        .has_role("user", 1, "editor", None)
        .await
        .unwrap());
    assert!(!permissions
        .has_permission("user", 1, "edit posts", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn multi_model_isolation(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();
    permissions
        .give_role("team", 1, "editor", None)
        .await
        .unwrap();

    assert!(permissions
        .has_role("user", 1, "editor", None)
        .await
        .unwrap());
    assert!(permissions
        .has_role("team", 1, "editor", None)
        .await
        .unwrap());
    permissions
        .revoke_role("user", 1, "editor", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_role("user", 1, "editor", None)
        .await
        .unwrap());
    assert!(permissions
        .has_role("team", 1, "editor", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn name_trimming_collapses_whitespace_aliases(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    let role = permissions.create_role("  admin  ", None).await.unwrap();
    assert_eq!(role.name, "admin");
    let again = permissions.create_role("admin", None).await.unwrap();
    assert_eq!(again.id, role.id);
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
async fn command_show_lists_roles_and_permissions(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("admin", None).await.unwrap();
    permissions
        .create_role("editor", Some("api"))
        .await
        .unwrap();
    permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    permissions
        .create_permission("delete posts", None)
        .await
        .unwrap();

    app.command("permission:show")
        .await
        .assert_successful()
        .assert_output_contains("Roles:")
        .assert_output_contains("admin (guard: web)")
        .assert_output_contains("editor (guard: api)")
        .assert_output_contains("Permissions:")
        .assert_output_contains("edit posts (guard: web)")
        .assert_output_contains("delete posts (guard: web)");
}

#[laravel::test(app = create)]
async fn command_show_reports_empty_lists(app: Application) {
    app.command("permission:show")
        .await
        .assert_successful()
        .assert_output_contains("Roles:")
        .assert_output_contains("(none)")
        .assert_output_contains("Permissions:");
}

#[laravel::test(app = create)]
async fn revoke_permission_removes_direct_permission(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("delete posts", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "delete posts", None)
        .await
        .unwrap();
    assert!(permissions
        .has_permission("user", 1, "delete posts", None)
        .await
        .unwrap());
    permissions
        .revoke_permission("user", 1, "delete posts", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_permission("user", 1, "delete posts", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn has_any_role_is_false_without_matching_roles(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("viewer", None).await.unwrap();
    assert!(!permissions
        .has_any_role("user", 1, &["admin", "editor"], None)
        .await
        .unwrap());
    permissions
        .give_role("user", 1, "viewer", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_any_role("user", 1, &["admin", "editor"], None)
        .await
        .unwrap());
    assert!(permissions
        .has_any_role("user", 1, &["viewer", "admin"], None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn can_is_false_without_the_permission(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    assert!(!permissions
        .can("user", 1, "edit posts", None)
        .await
        .unwrap());
    permissions
        .give_permission("user", 1, "edit posts", None)
        .await
        .unwrap();
    assert!(permissions
        .can("user", 1, "edit posts", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn created_timestamps_are_real_times_not_defaults(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    let role = permissions.create_role("editor", None).await.unwrap();
    assert_ne!(role.created_at, laravel::time::Timestamp::default());
    assert_ne!(role.updated_at, laravel::time::Timestamp::default());
    let permission = permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    assert_ne!(permission.created_at, laravel::time::Timestamp::default());
}

#[laravel::test(app = create)]
async fn cache_reset_clears_stale_permissions(app: Application) {
    use laravel::db;
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("delete posts", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "delete posts", None)
        .await
        .unwrap();
    assert!(permissions
        .has_permission("user", 1, "delete posts", None)
        .await
        .unwrap());
    let model_type = "user";
    let model_id: i64 = 1;
    db::query!(
        "DELETE FROM model_has_permissions WHERE model_type = {model_type} AND model_id = {model_id}"
    )
    .delete()
    .await
    .unwrap();
    assert!(permissions
        .has_permission("user", 1, "delete posts", None)
        .await
        .unwrap());
    app.command("permission:cache-reset")
        .await
        .assert_successful();
    assert!(!permissions
        .has_permission("user", 1, "delete posts", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn attack_whitespace_padded_names_match_canonical_role(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("admin", None).await.unwrap();
    permissions
        .give_role("user", 1, "  admin  ", None)
        .await
        .unwrap();
    assert!(permissions
        .has_role("user", 1, " admin", None)
        .await
        .unwrap());
    permissions
        .revoke_role("user", 1, " admin ", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_role("user", 1, "admin", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn attack_sync_with_unknown_role_does_not_strip_existing(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();
    let err = permissions
        .sync_roles("user", 1, &["does-not-exist"], None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");
    assert!(permissions
        .has_role("user", 1, "editor", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn attack_duplicate_give_role_is_idempotent(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();
    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();
    let roles = permissions.roles_of("user", 1, None).await.unwrap();
    assert_eq!(roles.len(), 1);
}

#[laravel::test(app = create)]
async fn attack_same_model_id_different_types_stay_isolated(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_permission("nuke", None).await.unwrap();
    permissions
        .give_permission("user", 99, "nuke", None)
        .await
        .unwrap();
    assert!(permissions.can("user", 99, "nuke", None).await.unwrap());
    assert!(!permissions.can("team", 99, "nuke", None).await.unwrap());
}

#[laravel::test(app = create)]
async fn attack_revoke_clears_shared_cache_without_reset_command(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_permission("secret", None).await.unwrap();
    permissions
        .give_permission("user", 1, "secret", None)
        .await
        .unwrap();
    let _ = permissions.permissions_of("user", 1, None).await.unwrap();
    permissions
        .revoke_permission("user", 1, "secret", None)
        .await
        .unwrap();
    assert!(!permissions.can("user", 1, "secret", None).await.unwrap());
}

#[laravel::test(app = create)]
async fn attack_default_guard_cannot_see_other_guard_admin(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("admin", Some("api")).await.unwrap();
    permissions
        .create_permission("billing", Some("api"))
        .await
        .unwrap();
    permissions
        .assign_permission_to_role("admin", "billing", Some("api"))
        .await
        .unwrap();
    permissions
        .give_role("user", 1, "admin", Some("api"))
        .await
        .unwrap();
    assert!(!permissions.can("user", 1, "billing", None).await.unwrap());
    assert!(permissions
        .can("user", 1, "billing", Some("api"))
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn sync_dedupes_duplicate_names(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions.create_role("viewer", None).await.unwrap();
    permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    permissions
        .create_permission("view posts", None)
        .await
        .unwrap();

    // A list built from checkboxes or a config file may repeat a name;
    // the sync succeeds and assigns each role once.
    permissions
        .sync_roles("user", 1, &["editor", "viewer", "editor"], None)
        .await
        .unwrap();
    let roles = permissions.roles_of("user", 1, None).await.unwrap();
    assert_eq!(roles.len(), 2);

    permissions
        .sync_permissions("user", 1, &["edit posts", "edit posts", "view posts"], None)
        .await
        .unwrap();
    let all = permissions.permissions_of("user", 1, None).await.unwrap();
    assert_eq!(all.len(), 2);
}

#[laravel::test(app = create)]
async fn revoke_of_a_missing_name_errors(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();

    // A typo'd revoke must error instead of silently doing nothing
    // while the caller believes the access was removed.
    let err = permissions
        .revoke_role("user", 1, "admn", None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");
    let err = permissions
        .revoke_permission("user", 1, "edti posts", None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");
    let err = permissions
        .revoke_permission_from_role("editor", "nope", None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");
    let err = permissions
        .revoke_permission_from_role("nope", "edit posts", None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");

    // Revoking a role the model does not hold, where the role exists,
    // still succeeds (there is nothing to remove).
    permissions
        .revoke_role("user", 1, "editor", None)
        .await
        .unwrap();
}

#[laravel::test(app = create)]
async fn commands_accept_a_guard_option(app: Application) {
    app.command("permission:create-role api-admin --guard api")
        .await
        .assert_successful();
    app.command("permission:create-permission \"bill\" --guard api")
        .await
        .assert_successful();

    let permissions = app.resolve::<Permissions>().await;
    assert!(permissions
        .find_role("api-admin", "api")
        .await
        .unwrap()
        .is_some());
    assert!(permissions
        .find_role("api-admin", "web")
        .await
        .unwrap()
        .is_none());
    assert!(permissions
        .find_permission("bill", "api")
        .await
        .unwrap()
        .is_some());
}

#[laravel::test(app = create)]
async fn has_any_permission_is_false_without_matching_permissions(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("view posts", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_any_permission("user", 1, &["edit posts", "delete posts"], None)
        .await
        .unwrap());
    permissions
        .give_permission("user", 1, "view posts", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_any_permission("user", 1, &["edit posts", "delete posts"], None)
        .await
        .unwrap());
    assert!(permissions
        .has_any_permission("user", 1, &["view posts", "edit posts"], None)
        .await
        .unwrap());
}
