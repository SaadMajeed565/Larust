//! String model ids: a UUID (or ULID, or any string key) identifies a
//! model just like an integer id, and the two id forms never collide.

use laravel::Application;
use rupirate_permission::{PermissionServiceProvider, Permissions};

/// Minimal test application: testing env, in-memory SQLite, and the
/// permission provider. Teams are off here.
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

const UUID: &str = "550e8400-e29b-41d4-a716-446655440000";
const OTHER_UUID: &str = "6ba7b810-9dad-11d1-80b4-00c04fd430c8";

#[laravel::test(app = create)]
async fn uuid_model_assign_and_check_round_trip(app: Application) {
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
        .give_role("user", UUID, "editor", None)
        .await
        .unwrap();
    assert!(permissions
        .has_role("user", UUID, "editor", None)
        .await
        .unwrap());
    // Inherited through the role.
    assert!(permissions
        .can("user", UUID, "edit posts", None)
        .await
        .unwrap());

    permissions
        .give_permission("user", UUID, "edit posts", None)
        .await
        .unwrap();
    assert!(permissions
        .has_direct_permission("user", UUID, "edit posts", None)
        .await
        .unwrap());

    permissions
        .revoke_permission("user", UUID, "edit posts", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_direct_permission("user", UUID, "edit posts", None)
        .await
        .unwrap());
    // The role still grants it.
    assert!(permissions
        .can("user", UUID, "edit posts", None)
        .await
        .unwrap());

    permissions
        .revoke_role("user", UUID, "editor", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_role("user", UUID, "editor", None)
        .await
        .unwrap());
    assert!(!permissions
        .can("user", UUID, "edit posts", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn uuid_and_integer_ids_never_collide(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions.create_role("viewer", None).await.unwrap();

    // The integer 42 and the string "42" are different models.
    permissions
        .give_role("user", 42, "editor", None)
        .await
        .unwrap();
    permissions
        .give_role("user", "42", "viewer", None)
        .await
        .unwrap();

    assert!(permissions
        .has_role("user", 42, "editor", None)
        .await
        .unwrap());
    assert!(!permissions
        .has_role("user", 42, "viewer", None)
        .await
        .unwrap());
    assert!(permissions
        .has_role("user", "42", "viewer", None)
        .await
        .unwrap());
    assert!(!permissions
        .has_role("user", "42", "editor", None)
        .await
        .unwrap());

    // Two different UUIDs are different models too.
    permissions
        .give_role("user", UUID, "editor", None)
        .await
        .unwrap();
    assert!(!permissions
        .has_role("user", OTHER_UUID, "editor", None)
        .await
        .unwrap());

    // Revoking one leaves the other alone.
    permissions
        .revoke_role("user", "42", "viewer", None)
        .await
        .unwrap();
    assert!(permissions
        .has_role("user", 42, "editor", None)
        .await
        .unwrap());
    assert!(!permissions
        .has_role("user", "42", "viewer", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn uuid_sync_replaces_only_that_model(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions.create_role("viewer", None).await.unwrap();
    permissions.create_role("admin", None).await.unwrap();

    permissions
        .give_role("user", UUID, "editor", None)
        .await
        .unwrap();
    permissions
        .give_role("user", 7, "admin", None)
        .await
        .unwrap();

    permissions
        .sync_roles("user", UUID, &["viewer"], None)
        .await
        .unwrap();
    assert!(permissions
        .has_role("user", UUID, "viewer", None)
        .await
        .unwrap());
    assert!(!permissions
        .has_role("user", UUID, "editor", None)
        .await
        .unwrap());
    // The integer model is untouched.
    assert!(permissions
        .has_role("user", 7, "admin", None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn uuid_give_is_idempotent(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();

    permissions
        .give_role("user", UUID, "editor", None)
        .await
        .unwrap();
    permissions
        .give_role("user", UUID, "editor", None)
        .await
        .unwrap();

    // One role, not two: the duplicate assign is a no-op.
    let roles = permissions.roles_of("user", UUID, None).await.unwrap();
    assert_eq!(roles.len(), 1);
}

#[laravel::test(app = create)]
async fn uuid_cache_does_not_leak_to_integer_id(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_permission("deploy", None).await.unwrap();

    // The string model "42" gets the permission and caches the list.
    permissions
        .give_permission("user", "42", "deploy", None)
        .await
        .unwrap();
    assert!(permissions.can("user", "42", "deploy", None).await.unwrap());

    // The integer model 42 must not see it, even though the string
    // model's list is cached: the cache keys differ (`42` vs
    // `text:42`).
    assert!(!permissions.can("user", 42, "deploy", None).await.unwrap());
}
