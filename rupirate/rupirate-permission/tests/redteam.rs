//! Red-team tests: attacks against the permission service. Each test
//! is an attack that must fail.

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
async fn cross_guard_assignment_fails_both_ways(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("admin", Some("web")).await.unwrap();
    permissions
        .create_permission("billing", Some("api"))
        .await
        .unwrap();

    // The web role and the api permission share no guard: assigning
    // under `web` fails because the permission does not exist there,
    // and under `api` it fails because the role does not exist there.
    let err = permissions
        .assign_permission_to_role("admin", "billing", Some("web"))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");
    let err = permissions
        .assign_permission_to_role("admin", "billing", Some("api"))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");

    // Nothing was attached either way.
    assert!(!permissions
        .has_permission("user", 1, "billing", Some("api"))
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn sync_with_duplicates_and_unknown_name_keeps_existing_roles(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("editor", None).await.unwrap();
    permissions.create_role("viewer", None).await.unwrap();
    permissions
        .give_role("user", 1, "viewer", None)
        .await
        .unwrap();

    // Duplicates are deduped, but an unknown name still fails, and
    // it fails before anything is deleted, so the existing role set
    // survives intact.
    let err = permissions
        .sync_roles("user", 1, &["editor", "editor", "nope"], None)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("does not exist"), "got {err}");
    let roles = permissions.roles_of("user", 1, None).await.unwrap();
    assert_eq!(roles.len(), 1);
    assert_eq!(roles[0].name, "viewer");
}

#[laravel::test(app = create)]
async fn empty_list_denies_even_for_a_user_holding_everything(app: Application) {
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_role("admin", None).await.unwrap();
    permissions
        .create_permission("edit posts", None)
        .await
        .unwrap();
    permissions
        .assign_permission_to_role("admin", "edit posts", None)
        .await
        .unwrap();
    permissions
        .give_role("user", 1, "admin", None)
        .await
        .unwrap();

    // The user holds every role and permission in the system, but a
    // check with no required names still denies: an empty required
    // list must never open a route.
    assert!(!permissions
        .has_all_roles("user", 1, &[], None)
        .await
        .unwrap());
    assert!(!permissions
        .has_all_permissions("user", 1, &[], None)
        .await
        .unwrap());
}

#[laravel::test(app = create)]
async fn out_of_band_revoke_stays_stale_until_reset(app: Application) {
    use laravel::db;
    let permissions = app.resolve::<Permissions>().await;
    permissions.create_permission("deploy", None).await.unwrap();
    permissions
        .give_permission("user", 1, "deploy", None)
        .await
        .unwrap();
    assert!(permissions.can("user", 1, "deploy", None).await.unwrap());

    // Another process (or raw SQL) removes the permission out of band.
    // This process's shared cache still grants it until the reset
    // bumps the generation: the reset is what closes the window.
    let model_type = "user";
    let model_id: i64 = 1;
    db::query!(
        "DELETE FROM model_has_permissions WHERE model_type = {model_type} AND model_id = {model_id}"
    )
    .delete()
    .await
    .unwrap();
    assert!(permissions.can("user", 1, "deploy", None).await.unwrap());
    permissions.forget_cached_permissions().await;
    assert!(!permissions.can("user", 1, "deploy", None).await.unwrap());
}
