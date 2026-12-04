//! Red-team regression tests: each test proves an attack or failure
//! the audit found is now blocked. Where the audit proved a finding
//! live with a throwaway test, that test is resurrected here as a
//! permanent one — it must fail on the pre-fix code.

use laravel::auth::{Authenticatable, Authenticate, Authenticated, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{create, model, update};
use laravel::testing::MakesHttpRequests;
use laravel::time::Timestamp;
use laravel::time::ToSpan;
use laravel::Application;
use rupirate_sanctum::{
    CheckAbilities, Sanctum, SanctumConfig, SanctumGuard, SanctumServiceProvider,
    SANCTUM_TOKEN_ID_KEY,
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

/// A second user model, so the guard's type check has something to
/// confuse the first model with. Both tables start at id 1.
#[model]
#[derive(Authenticatable)]
pub struct Admin {
    pub id: i64,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Test application: the sanctum provider, both guards, a user route,
/// an admin route, and a route behind an empty ability list.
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
            services.singleton(|_| async move { Ok(SanctumGuard::<Admin>::new()) });
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route
                    .middleware(Authenticate::via::<SanctumGuard<User>>())
                    .group(|route| {
                        route.get("/me", me);
                        // An empty ability list: must deny, never open.
                        route
                            .middleware(CheckAbilities::new(Vec::<String>::new()))
                            .group(|route| {
                                route.get("/open", open);
                            });
                    });
                route
                    .middleware(Authenticate::via::<SanctumGuard<Admin>>())
                    .group(|route| {
                        route.get("/admin-me", admin_me);
                    });
            });
        })
        .create()
}

async fn me(user: Authenticated<User>) -> String {
    user.0.email.clone()
}

async fn admin_me(user: Authenticated<Admin>) -> String {
    user.0.email.clone()
}

async fn open() -> &'static str {
    "open ok"
}

/// The `users` table belongs to the application, not the package, so
/// the tests create it themselves.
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

async fn ensure_admins_table() {
    let connection = laravel::db::default_connection().unwrap();
    if !connection.schema().has_table("admins").await.unwrap() {
        connection
            .schema()
            .create("admins", |table| {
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

async fn make_admin(email: &str) -> Admin {
    ensure_admins_table().await;
    create!(Admin {
        email: email.to_owned(),
        password: laravel::hash::make("secret").await.unwrap(),
        remember_token: None,
    })
    .await
    .unwrap()
}

/// R-H1: the guard checks `tokenable_type`. A token minted for a
/// regular user must not authenticate as an admin, even when both
/// are id 1. Before the fix this returned 200 as the admin.
#[laravel::test(app = create)]
async fn user_token_does_not_authenticate_as_admin(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("user@example.com").await;
    let admin = make_admin("admin@example.com").await;
    assert_eq!(user.id, 1, "both tables start at id 1");
    assert_eq!(admin.id, 1, "both tables start at id 1");

    let user_token = sanctum
        .create_token(&user, "api", &["*"], None)
        .await
        .unwrap();

    // The user's token authenticates as the user ...
    app.get("/api/me")
        .header(
            "authorization",
            format!("Bearer {}", user_token.plain_text_token),
        )
        .await
        .assert_ok()
        .assert_see("user@example.com");

    // ... but not as the admin.
    app.get("/api/admin-me")
        .header(
            "authorization",
            format!("Bearer {}", user_token.plain_text_token),
        )
        .await
        .assert_unauthorized();

    // An admin token still works on the admin route.
    let admin_token = sanctum
        .create_token(&admin, "api", &["*"], None)
        .await
        .unwrap();
    app.get("/api/admin-me")
        .header(
            "authorization",
            format!("Bearer {}", admin_token.plain_text_token),
        )
        .await
        .assert_ok()
        .assert_see("admin@example.com");
}

/// R-M1: an empty ability list denies. Before the fix,
/// `CheckAbilities::new([])` let every authenticated token through
/// (vacuous truth in `can_all`).
#[laravel::test(app = create)]
async fn empty_ability_list_denies(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let reader = sanctum
        .create_token(&user, "reader", &["read"], None)
        .await
        .unwrap();

    // The model-level check is fail-closed on an empty list.
    assert!(!reader.token.can_all(&[]), "can_all([]) must be false");

    app.get("/api/open")
        .header(
            "authorization",
            format!("Bearer {}", reader.plain_text_token),
        )
        .await
        .assert_forbidden();
}

/// R-L1: `current_token()` re-checks expiry. The guard validated the
/// token at auth time; if the token expired since, the caller must
/// get `None`, not the dead token.
#[laravel::test(app = create)]
async fn current_token_rechecks_expiry(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let mut created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();

    // Stash the token id in the context, as the guard does.
    laravel::context::add(SANCTUM_TOKEN_ID_KEY, created.token.id);
    assert!(
        sanctum.current_token().await.unwrap().is_some(),
        "live token is returned"
    );

    // Expire the token, then current_token must return None.
    update!(created.token {
        expires_at: Some(Timestamp::now() - 1i64.hours())
    })
    .await
    .unwrap();
    assert!(
        sanctum.current_token().await.unwrap().is_none(),
        "expired token is not returned"
    );
}

use std::sync::{Mutex, OnceLock};

/// A test logger that records `rupirate_sanctum` log lines, so the
/// audit-logging tests can assert on them. Installed once per
/// process; other tests in this file never read the buffer.
static LOG_RECORDS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static TEST_LOGGER: TestLogger = TestLogger;

struct TestLogger;

impl log::Log for TestLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.target().starts_with("rupirate_sanctum")
    }

    fn log(&self, record: &log::Record) {
        if let Some(records) = LOG_RECORDS.get() {
            if let Ok(mut records) = records.lock() {
                records.push(format!("{}", record.args()));
            }
        }
    }

    fn flush(&self) {}
}

fn install_test_logger() {
    LOG_RECORDS.get_or_init(|| Mutex::new(Vec::new()));
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = log::set_logger(&TEST_LOGGER);
        log::set_max_level(log::LevelFilter::Trace);
    });
}

/// A snapshot of the log lines recorded so far. The buffer is never
/// drained: tests run in parallel in one process, so each test
/// filters for its own unique marker instead of taking records
/// another test may have produced.
fn log_records() -> Vec<String> {
    LOG_RECORDS.get().unwrap().lock().unwrap().clone()
}

/// A-M1: auth events are logged (and never carry a secret). The
/// create line names the token; failed auth names the id and the
/// reason; revocation names the id. No line ever contains the
/// plaintext token.
#[laravel::test(app = create)]
async fn audit_logging_records_auth_events(app: Application) {
    install_test_logger();
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let created = sanctum
        .create_token(&user, "audit-log-probe", &["read"], None)
        .await
        .unwrap();

    // The buffer is shared with the other tests in this file, so each
    // assertion filters for this test's own marker (its unique token
    // name, or its token id) rather than taking records another test
    // may have produced.
    let records = log_records();
    assert!(
        records
            .iter()
            .any(|line| line.contains("created") && line.contains("audit-log-probe")),
        "token creation is logged, got: {records:?}"
    );
    assert!(
        !records
            .iter()
            .any(|line| line.contains(&created.plain_text_token)),
        "no log line carries the plaintext token"
    );

    // Wrong secret, unknown id, expired token: each failure is logged
    // with the id and the reason, never the secret.
    let (id, _) = created.plain_text_token.split_once('|').unwrap();
    assert!(sanctum
        .find_token(&format!("{id}|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"))
        .await
        .unwrap()
        .is_none());
    assert!(sanctum
        .find_token("999|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        .await
        .unwrap()
        .is_none());
    let expired = sanctum
        .create_token(
            &user,
            "audit-log-expired",
            &["read"],
            Some(Timestamp::now() - 1i64.hours()),
        )
        .await
        .unwrap();
    assert!(sanctum
        .find_token(&expired.plain_text_token)
        .await
        .unwrap()
        .is_none());

    let records = log_records();
    assert!(
        records
            .iter()
            .any(|line| line.contains(&format!("token {id} (wrong secret)"))),
        "wrong-secret failure is logged, got: {records:?}"
    );
    assert!(
        records
            .iter()
            .any(|line| line.contains("unknown token id 999")),
        "unknown-id failure is logged, got: {records:?}"
    );
    assert!(
        records
            .iter()
            .any(|line| line.contains(&format!("token {} (expired)", expired.token.id))),
        "expired-token failure is logged, got: {records:?}"
    );
    assert!(
        !records
            .iter()
            .any(|line| line.contains(&created.plain_text_token)
                || line.contains(&expired.plain_text_token)),
        "no failure line carries a plaintext token"
    );

    sanctum.revoke(created.token).await.unwrap();
    let records = log_records();
    assert!(
        records
            .iter()
            .any(|line| line.contains(&format!("token {id} revoked"))),
        "revocation is logged, got: {records:?}"
    );
}

/// A-M4: a token for a deleted user is rejected at the guard (the
/// user `find` returns `None`, so the guard fails closed).
#[laravel::test(app = create)]
async fn deleted_user_token_is_rejected(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("gone@example.com").await;
    let created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();
    user.delete().await.unwrap();

    app.get("/api/me")
        .header(
            "authorization",
            format!("Bearer {}", created.plain_text_token),
        )
        .await
        .assert_unauthorized();
}

/// A-M2: the list API finds a user's tokens (oldest first), and
/// revoke-by-id is scoped to the user — it cannot touch another
/// user's token.
#[laravel::test(app = create)]
async fn list_tokens_and_revoke_by_id(app: Application) {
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

    let listed = sanctum.list_tokens_for(&alice).await.unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].id, alice_one.token.id, "oldest first");
    assert_eq!(listed[1].id, alice_two.token.id);

    assert!(
        sanctum
            .revoke_for_user(&alice, alice_one.token.id)
            .await
            .unwrap(),
        "revoking your own token by id works"
    );
    assert!(sanctum
        .find_token(&alice_one.plain_text_token)
        .await
        .unwrap()
        .is_none());
    assert!(
        !sanctum
            .revoke_for_user(&alice, bob_one.token.id)
            .await
            .unwrap(),
        "cannot revoke another user's token by id"
    );
    assert!(
        sanctum
            .find_token(&bob_one.plain_text_token)
            .await
            .unwrap()
            .is_some(),
        "bob's token survives"
    );
    assert!(
        !sanctum.revoke_for_user(&alice, 9999).await.unwrap(),
        "unknown id revokes nothing"
    );
}

/// A-L1: `create_token` rejects over-long names, too many abilities,
/// empty abilities, and over-long abilities — and still accepts a
/// valid token.
#[laravel::test(app = create)]
async fn create_token_rejects_bad_inputs(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;

    assert!(
        sanctum
            .create_token(&user, &"n".repeat(256), &["read"], None)
            .await
            .is_err(),
        "name over 255 chars is rejected"
    );
    assert!(
        sanctum
            .create_token(&user, "ok", &["read"; 101], None)
            .await
            .is_err(),
        "more than 100 abilities is rejected"
    );
    assert!(
        sanctum
            .create_token(&user, "ok", &[""], None)
            .await
            .is_err(),
        "an empty ability is rejected"
    );
    let long_ability = "a".repeat(256);
    assert!(
        sanctum
            .create_token(&user, "ok", &[long_ability.as_str()], None)
            .await
            .is_err(),
        "an ability over 255 chars is rejected"
    );
    assert!(
        sanctum
            .create_token(&user, "ok", &["read"], None)
            .await
            .is_ok(),
        "a valid token is still accepted"
    );
}

/// A-L2: an absurd `SANCTUM_EXPIRATION` fails the call with an error,
/// never a panic — both when the `u64` cannot convert to `i64` and
/// when the resulting timestamp would overflow.
#[laravel::test(app = create)]
async fn huge_expiration_errors_instead_of_panicking(app: Application) {
    let _ = &app;
    let user = make_user("taylor@example.com").await;
    let huge = Sanctum::new(SanctumConfig {
        expiration_minutes: u64::MAX,
        refresh_last_used_at: true,
        ..Default::default()
    });
    assert!(
        huge.create_token(&user, "api", &["read"], None)
            .await
            .is_err(),
        "u64::MAX minutes is rejected, not a panic"
    );
    let overflow = Sanctum::new(SanctumConfig {
        expiration_minutes: i64::MAX as u64,
        refresh_last_used_at: true,
        ..Default::default()
    });
    assert!(
        overflow
            .create_token(&user, "api", &["read"], None)
            .await
            .is_err(),
        "i64::MAX minutes overflows the timestamp and is rejected"
    );
}

/// R-L6: an over-long bearer token is rejected before hashing.
/// A well-formed but unknown token still just misses.
#[laravel::test(app = create)]
async fn overlong_bearer_token_is_rejected(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let huge = "x".repeat(10_000);
    assert!(sanctum.find_token(&huge).await.unwrap().is_none());
    let at_cap = format!("1|{}", "a".repeat(40));
    assert!(sanctum.find_token(&at_cap).await.unwrap().is_none());
}

/// R-L7: the `last_used_at` refresh can be turned off, so a
/// read-heavy API stops paying a database write per request.
#[laravel::test(app = create)]
async fn last_used_at_refresh_can_be_disabled(app: Application) {
    let _ = &app;
    let user = make_user("taylor@example.com").await;
    let no_refresh = Sanctum::new(SanctumConfig {
        expiration_minutes: 0,
        refresh_last_used_at: false,
        ..Default::default()
    });
    let created = no_refresh
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();
    let found = no_refresh
        .find_token(&created.plain_text_token)
        .await
        .unwrap()
        .unwrap();
    assert!(found.last_used_at.is_none(), "no write when refresh is off");
}

/// A-M4: a non-default `SANCTUM_EXPIRATION` is applied to new tokens.
#[laravel::test(app = create)]
async fn non_default_expiration_is_applied(app: Application) {
    let _ = &app;
    let user = make_user("taylor@example.com").await;
    let timed = Sanctum::new(SanctumConfig {
        expiration_minutes: 60,
        refresh_last_used_at: true,
        ..Default::default()
    });
    let created = timed
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();
    let expires_at = created.token.expires_at.expect("a 60-minute expiry is set");
    let in_59 = Timestamp::now() + 59i64.minutes();
    let in_61 = Timestamp::now() + 61i64.minutes();
    assert!(
        expires_at > in_59 && expires_at < in_61,
        "expires about 60 minutes out"
    );
}

/// A-L4 / R-L8: tokens orphaned by a deleted user can still be
/// cleaned up by the stored type name + id, even though the user
/// object (and `revoke_all_for`) is gone.
#[laravel::test(app = create)]
async fn revoke_all_for_type_cleans_orphans(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("gone@example.com").await;
    let created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();
    user.delete().await.unwrap();
    let count = sanctum
        .revoke_all_for_type(std::any::type_name::<User>(), "1")
        .await
        .unwrap();
    assert_eq!(count, 1);
    assert!(sanctum
        .find_token(&created.plain_text_token)
        .await
        .unwrap()
        .is_none());
}

/// A-L3: corrupt abilities JSON is treated as no abilities
/// (fail-closed), and the corruption is logged rather than silent.
#[laravel::test(app = create)]
async fn corrupt_abilities_json_is_no_abilities(app: Application) {
    install_test_logger();
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();
    assert!(created.token.can("read"));
    let mut token = created.token;
    update!(token {
        abilities: "not json".to_owned()
    })
    .await
    .unwrap();
    assert!(token.abilities_list().is_empty());
    assert!(!token.can("read"), "corrupt abilities grant nothing");
    let records = log_records();
    assert!(
        records
            .iter()
            .any(|line| line.contains("unparsable abilities")),
        "corrupt abilities are logged, got: {records:?}"
    );
}

/// A-M3: the index migration ran — the `(tokenable_type,
/// tokenable_id)` and `expires_at` filters are indexed, so
/// `revoke_all_for`, `list_tokens_for`, and `prune_expired` no
/// longer full-scan the table.
#[laravel::test(app = create)]
async fn token_indexes_exist(app: Application) {
    let _ = &app;
    let connection = laravel::db::default_connection().unwrap();
    assert!(
        connection
            .schema()
            .has_index("personal_access_tokens", ["tokenable_type", "tokenable_id"])
            .await
            .unwrap(),
        "composite index on (tokenable_type, tokenable_id) exists"
    );
    assert!(
        connection
            .schema()
            .has_index("personal_access_tokens", ["expires_at"])
            .await
            .unwrap(),
        "index on expires_at exists"
    );
}

/// Acting as a user must not authenticate as an admin: the
/// acting-as type is checked exactly like a bearer token's type.
/// Before the type check this would have loaded the admin with
/// the same id.
#[laravel::test(app = create)]
async fn acting_as_user_does_not_authenticate_as_admin(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("user@example.com").await;
    let _admin = make_admin("admin@example.com").await;

    sanctum.acting_as(&user, &["*"]);
    app.get("/api/admin-me").await.assert_unauthorized();
    app.get("/api/me")
        .await
        .assert_ok()
        .assert_see("user@example.com");
}

/// Acting as a user that no longer exists must not authenticate:
/// the guard loads the user itself, so a deleted user is a guest,
/// not a stale identity.
#[laravel::test(app = create)]
async fn acting_as_deleted_user_is_a_guest(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("ghost@example.com").await;
    sanctum.acting_as(&user, &["*"]);
    user.delete().await.unwrap();
    app.get("/api/me").await.assert_unauthorized();
}

/// A retrieval callback that returns garbage must not
/// authenticate: the returned string still goes through the
/// token lookup and hash check.
#[laravel::test(app = create)]
async fn retrieval_callback_garbage_does_not_authenticate(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    sanctum.set_token_retrieval_callback(|_| {
        Some("1|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned())
    });
    app.get("/api/me").await.assert_unauthorized();
}

/// An authentication callback that returns `true` for an invalid
/// token must not admit it: the callback cannot override
/// Sanctum's own checks (unknown id, wrong secret, wrong type,
/// expired).
#[laravel::test(app = create)]
async fn authentication_callback_cannot_admit_an_invalid_token(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let _created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();

    // Allow everything the callback sees.
    sanctum.set_token_authentication_callback(|_, _| true);
    // An unknown token id still fails (there is no token to call
    // the callback with).
    app.get("/api/me")
        .header(
            "authorization",
            "Bearer 999|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .await
        .assert_unauthorized();
    // A wrong secret still fails.
    app.get("/api/me")
        .header(
            "authorization",
            "Bearer 1|aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .await
        .assert_unauthorized();
    // A token for the wrong user type still fails, even though the
    // callback said yes.
    let admin = make_admin("admin@example.com").await;
    let admin_token = sanctum
        .create_token(&admin, "api", &["read"], None)
        .await
        .unwrap();
    app.get("/api/me")
        .header(
            "authorization",
            format!("Bearer {}", admin_token.plain_text_token),
        )
        .await
        .assert_unauthorized();
}

/// Revoking a transient token is a no-op and must not delete a
/// real token: a transient token has id `0`, and there is no row
/// with id `0`.
#[laravel::test(app = create)]
async fn revoking_a_transient_token_deletes_nothing(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();

    sanctum.acting_as(&user, &["*"]);
    let transient = rupirate_sanctum::PersonalAccessToken::transient(
        std::any::type_name::<User>(),
        &user.id.to_string(),
        &["*".to_owned()],
    );
    assert!(transient.is_transient());
    sanctum.revoke(transient).await.unwrap();
    // The real token survives.
    assert!(sanctum
        .find_token(&created.plain_text_token)
        .await
        .unwrap()
        .is_some());
    let _ = app;
}

/// A bearer token with a tampered checksum still fails when the
/// secret is wrong: the checksum is only a label, the SHA-256
/// hash is the check. (A token whose checksum was altered but
/// whose random part is intact authenticates — the checksum is
/// not verified on lookup, by design, so old tokens keep
/// working.)
#[laravel::test(app = create)]
async fn tampered_secret_still_fails(app: Application) {
    let sanctum = app.resolve::<Sanctum>().await;
    let user = make_user("taylor@example.com").await;
    let created = sanctum
        .create_token(&user, "api", &["read"], None)
        .await
        .unwrap();
    let (id, secret) = created.plain_text_token.split_once('|').unwrap();
    let mut tampered = secret.to_owned();
    tampered.replace_range(0..1, "z");
    assert!(sanctum
        .find_token(&format!("{id}|{tampered}"))
        .await
        .unwrap()
        .is_none());
}
