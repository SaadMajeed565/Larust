use laravel::Application;
use rupirate_permission::{PermissionServiceProvider, Permissions};

/// Test application with Spatie-style wildcard matching enabled.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("PERMISSION_ENABLE_WILDCARD", "true")
        .refresh_database()
        .with_providers(|providers| {
            providers.add(PermissionServiceProvider);
        })
        .create()
}

/// Same app, but wildcards off (the default): checks are exact name
/// matches.
fn create_plain() -> Application {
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
async fn wildcard_grant_matches_concrete_permissions(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("posts.*", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "posts.*", None)
        .await
        .unwrap();

    assert!(permissions
        .can("user", 1, "posts.create", None)
        .await
        .unwrap());
    assert!(permissions
        .can("user", 1, "posts.edit", None)
        .await
        .unwrap());
    assert!(permissions
        .can("user", 1, "posts.delete", None)
        .await
        .unwrap());
    assert!(permissions
        .can("user", 1, "posts.create.1", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn wildcard_does_not_over_grant(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("posts.*", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "posts.*", None)
        .await
        .unwrap();

    // A different resource is not covered.
    assert!(!permissions
        .can("user", 1, "comments.create", None)
        .await
        .unwrap());
    // `posts.*` covers things under posts, not the bare name itself.
    assert!(!permissions.can("user", 1, "posts", None).await.unwrap());
}

#[laravel::test(app = create)]
async fn star_resource_matches_any_create(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("*.create", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "*.create", None)
        .await
        .unwrap();

    assert!(permissions
        .can("user", 1, "posts.create", None)
        .await
        .unwrap());
    assert!(permissions
        .can("user", 1, "users.create", None)
        .await
        .unwrap());
    assert!(!permissions
        .can("user", 1, "posts.edit", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn comma_syntax_matches_listed_actions(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("posts.create,edit", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "posts.create,edit", None)
        .await
        .unwrap();

    assert!(permissions
        .can("user", 1, "posts.create", None)
        .await
        .unwrap());
    assert!(permissions
        .can("user", 1, "posts.edit", None)
        .await
        .unwrap());
    assert!(!permissions
        .can("user", 1, "posts.delete", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn non_wildcard_permission_still_matches_exactly(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "edit posts", None)
        .await
        .unwrap();

    assert!(permissions
        .can("user", 1, "edit posts", None)
        .await
        .unwrap());
    assert!(!permissions
        .can("user", 1, "edit articles", None)
        .await
        .unwrap());
    assert!(!permissions.can("user", 1, "edit", None).await.unwrap());
}

#[laravel::test(app = create_plain)]
async fn wildcards_off_by_default(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    assert!(!permissions.wildcard_enabled());
    permissions
        .create_permission("posts.*", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "posts.*", None)
        .await
        .unwrap();

    // With wildcards off, `posts.*` is just a literal name: it only
    // matches itself.
    assert!(!permissions
        .can("user", 1, "posts.create", None)
        .await
        .unwrap());
    assert!(permissions.can("user", 1, "posts.*", None).await.unwrap());
}

#[laravel::test(app = create)]
async fn wildcard_through_roles(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions
        .create_permission("posts.*", None)
        .await
        .unwrap();
    permissions
        .assign_permission_to_role("editor", "posts.*", None)
        .await
        .unwrap();
    permissions
        .give_role("user", 1, "editor", None)
        .await
        .unwrap();

    assert!(permissions
        .can("user", 1, "posts.create", None)
        .await
        .unwrap());
    assert!(!permissions
        .can("user", 1, "comments.create", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn wildcard_in_any_and_all_checks(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("posts.*", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "posts.*", None)
        .await
        .unwrap();

    assert!(permissions
        .has_any_permission("user", 1, &["comments.create", "posts.edit"], None)
        .await
        .unwrap());
    assert!(!permissions
        .has_any_permission("user", 1, &["comments.create", "comments.edit"], None)
        .await
        .unwrap());
    assert!(permissions
        .has_all_permissions("user", 1, &["posts.create", "posts.edit"], None)
        .await
        .unwrap());
    assert!(!permissions
        .has_all_permissions("user", 1, &["posts.create", "comments.create"], None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn wildcard_direct_permission(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions
        .create_permission("posts.*", None)
        .await
        .unwrap();
    permissions
        .give_permission("user", 1, "posts.*", None)
        .await
        .unwrap();

    assert!(permissions
        .has_direct_permission("user", 1, "posts.create", None)
        .await
        .unwrap());
    assert!(!permissions
        .has_direct_permission("user", 1, "comments.create", None)
        .await
        .unwrap());
}
