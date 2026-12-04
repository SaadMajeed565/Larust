use laravel::auth::{Authenticatable, Authenticate, Authenticated, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{create, model};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::time::Timestamp;
use laravel::time::ToSpan;
use laravel::Application;
use rupirate_sanctum::{
    CheckAbilities, CheckAbility, Sanctum, SanctumConfig, SanctumGuard, SanctumServiceProvider,
};

/// A model user, for the guard tests.
#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Minimal test application: testing env + the sanctum provider + the
/// guard registered for the test `User` + protected routes.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .refresh_database()
        .with_providers(|providers| {
            providers.add(SanctumServiceProvider);
        })
        .with_services(|services| {
            services.singleton(|_| async move { Ok(SanctumGuard::<User>::new()) });
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route
                    .middleware(Authenticate::via::<SanctumGuard<User>>())
                    .group(|route| {
                        route.get("/me", me);
                        route
                            .middleware(CheckAbilities::new(["admin"]))
                            .group(|route| {
                                route.get("/admin", admin);
                            });
                        route
                            .middleware(CheckAbility::new(["read", "admin"]))
                            .group(|route| {
                                route.get("/either", either);
                            });
                    });
            });
        })
        .create()
}

async fn me(user: Authenticated<User>) -> String {
    user.0.email.clone()
}

async fn admin() -> &'static str {
    "admin ok"
}

async fn either() -> &'static str {
    "either ok"
}

/// The `users` table belongs to the application, not the package, so the
/// tests create it themselves.
async fn ensure_users_table() {
    let connection = laravel::db::default_connection().unwrap();
    if !connection.schema().has_table("users").await.unwrap() {
        connection
            .schema()
            .create("users", |table| {
                table.id();
                table.string("email").unique();
                table.string("password");
                table.string("remember_token").nullable();
                table.timestamps();
            })
            .await
            .unwrap();
    }
}

async fn make_user(email: &str) -> User {
    ensure_users_table().await;
    create!(User {
        email: email.to_owned(),
        password: laravel::hash::make("secret").await.unwrap(),
        remember_token: None,
    })
    .await
    .unwrap()
}

#[laravel::test(app = create)]
async fn token_create_and_find(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;

    let created = sanctum
        .create_token(&user, "ci-deploy", &["read"], None)
        .await
        .unwrap();
    let (id, secret) = created.plain_text_token.split_once('|').unwrap();
    assert_eq!(id.parse::<i64>().unwrap(), created.token.id);
    assert_eq!(secret.len(), 40, "the secret is 40 characters");
    assert_eq!(created.token.name, "ci-deploy");
    assert_eq!(created.token.tokenable_id, user.id.to_string());
    assert!(created.token.can("read"));
    assert!(!created.token.can("write"));
    assert!(created.token.last_used_at.is_none());

    let found = sanctum
        .find_token(&created.plain_text_token)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.id, created.token.id);
    assert!(found.last_used_at.is_some(), "use refreshes last_used_at");
}

#[laravel::test(app = create)]
async fn stored_token_is_a_hash_not_the_plaintext(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let created = sanctum
        .create_token(&user, "api", &["*"], None)
        .await
        .unwrap();
    assert_ne!(created.token.token, created.plain_text_token);
    assert_eq!(created.token.token.len(), 64, "SHA-256 hex");
    assert!(
        created.token.token.chars().all(|c| c.is_ascii_hexdigit()),
        "the stored token is hex"
    );
}

#[laravel::test(app = create)]
async fn wrong_secret_unknown_id_and_garbage_are_rejected(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();

    assert!(sanctum
        .find_token("999|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        .await
        .unwrap()
        .is_none());
    let (id, _) = created.plain_text_token.split_once('|').unwrap();
    assert!(sanctum
        .find_token(&format!("{id}|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"))
        .await
        .unwrap()
        .is_none());
    assert!(sanctum.find_token("garbage").await.unwrap().is_none());
    assert!(sanctum.find_token("").await.unwrap().is_none());
}

#[laravel::test(app = create)]
async fn expired_token_is_rejected(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let created = sanctum
        .create_token(
            &user,
            "short-lived",
            &["read"],
            Some(Timestamp::now() - 1i64.hours()),
        )
        .await
        .unwrap();
    assert!(created.token.is_expired());
    assert!(sanctum
        .find_token(&created.plain_text_token)
        .await
        .unwrap()
        .is_none());
}

#[laravel::test(app = create)]
async fn revoke_and_revoke_all(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let alice = make_user("alice@example.com").await;
    let bob = make_user("bob@example.com").await;

    let alice_one = sanctum
        .create_token(&alice, "one", &["read"], None)
        .await
        .unwrap();
    let alice_two = sanctum
        .create_token(&alice, "two", &["read"], None)
        .await
        .unwrap();
    let bob_one = sanctum
        .create_token(&bob, "one", &["read"], None)
        .await
        .unwrap();

    sanctum.revoke(alice_one.token).await.unwrap();
    assert!(sanctum
        .find_token(&alice_one.plain_text_token)
        .await
        .unwrap()
        .is_none());

    assert_eq!(sanctum.revoke_all_for(&alice).await.unwrap(), 1);
    assert!(sanctum
        .find_token(&alice_two.plain_text_token)
        .await
        .unwrap()
        .is_none());
    assert!(
        sanctum
            .find_token(&bob_one.plain_text_token)
            .await
            .unwrap()
            .is_some(),
        "bob's token survives"
    );
}

#[laravel::test(app = create)]
async fn prune_expired_deletes_only_expired(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let expired = sanctum
        .create_token(
            &user,
            "old",
            &["read"],
            Some(Timestamp::now() - 1i64.hours()),
        )
        .await
        .unwrap();
    let live = sanctum
        .create_token(&user, "live", &["read"], None)
        .await
        .unwrap();

    assert_eq!(sanctum.prune_expired().await.unwrap(), 1);
    assert!(sanctum
        .find_token(&expired.plain_text_token)
        .await
        .unwrap()
        .is_none());
    assert!(sanctum
        .find_token(&live.plain_text_token)
        .await
        .unwrap()
        .is_some());

    app.command("sanctum:prune-expired")
        .await
        .assert_successful()
        .assert_error_output_contains("Pruned 0 expired token(s).");
}

#[laravel::test(app = create)]
async fn guard_authenticates_bearer_token(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();

    app.get("/api/me")
        .header(
            "authorization",
            format!("Bearer {}", created.plain_text_token),
        )
        .await
        .assert_ok()
        .assert_see("taylor@example.com");

    app.get("/api/me").await.assert_unauthorized();

    app.get("/api/me")
        .header(
            "authorization",
            "Bearer 1|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .await
        .assert_unauthorized();
}

#[laravel::test(app = create)]
async fn abilities_middleware_allows_and_denies(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let reader = sanctum
        .create_token(&user, "reader", &["read"], None)
        .await
        .unwrap();
    let admin = sanctum
        .create_token(&user, "admin", &["*"], None)
        .await
        .unwrap();

    // `read` satisfies "read OR admin", but not "admin".
    app.get("/api/either")
        .header(
            "authorization",
            format!("Bearer {}", reader.plain_text_token),
        )
        .await
        .assert_ok()
        .assert_see("either ok");
    app.get("/api/admin")
        .header(
            "authorization",
            format!("Bearer {}", reader.plain_text_token),
        )
        .await
        .assert_forbidden();

    // `*` satisfies everything.
    app.get("/api/admin")
        .header(
            "authorization",
            format!("Bearer {}", admin.plain_text_token),
        )
        .await
        .assert_ok()
        .assert_see("admin ok");
}

#[laravel::test(app = create)]
async fn config_defaults(app: Application) {
    let config = app.config().section::<SanctumConfig>();
    assert_eq!(config.expiration_minutes, 0);
    assert!(config.refresh_last_used_at);
}
