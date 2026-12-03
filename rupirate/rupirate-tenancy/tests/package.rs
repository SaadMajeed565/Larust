use laravel::model::{create, model};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::time::Timestamp;
use laravel::Application;
use rupirate_tenancy::{
    IdentifyTenant, Tenancy, TenancyServiceProvider, TenantCache, TenantStorage,
};

/// Minimal test application: testing env + the tenancy provider + a
/// tenant-identified `/whoami` route.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .refresh_database()
        .with_providers(|providers| {
            providers.add(TenancyServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.middleware(IdentifyTenant).group(|route| {
                    route.get("/whoami", whoami);
                });
            });
        })
        .create()
}

/// Same app, but tenants are identified by the `X-Tenant` header.
fn create_header() -> Application {
    std::env::set_var("TENANCY_IDENTIFICATION", "header");
    create()
}

/// Reports the current tenant id (or `central`) for the request.
async fn whoami() -> String {
    Tenancy::current_id().unwrap_or_else(|| "central".to_owned())
}

/// A model that lives in a tenant's database, for isolation tests.
#[model]
pub struct Note {
    #[key]
    pub id: i64,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[laravel::test(app = create)]
async fn tenant_create_and_lookup(app: Application) {
    let tenancy = app.resolve::<Tenancy>().await;
    let tenant = tenancy
        .create("acme", "acme.example.com", "sqlite::memory:")
        .await
        .unwrap();

    assert_eq!(tenant.id, "acme");
    assert_eq!(tenant.domain, "acme.example.com");

    assert_eq!(
        tenancy.find("acme").await.unwrap().unwrap().domain,
        "acme.example.com"
    );
    assert_eq!(
        tenancy
            .find_by_domain("acme.example.com")
            .await
            .unwrap()
            .unwrap()
            .id,
        "acme"
    );
    assert!(tenancy.find("missing").await.unwrap().is_none());
    assert_eq!(tenancy.all().await.unwrap().len(), 1);

    assert_eq!(tenancy.connection_name(&tenant), "tenant_acme");
    assert_eq!(tenancy.queue_name(&tenant), "tenant-acme");
    assert_eq!(
        tenancy.database_url(&tenant),
        "sqlite::memory:",
        "a full URL is used as-is"
    );
}

#[laravel::test(app = create)]
async fn database_url_template_builds_url_from_name(app: Application) {
    let tenancy = app.resolve::<Tenancy>().await;
    let mut config = tenancy.config().clone();
    config.database_url_template = "sqlite:///data/{tenant}.db".to_owned();
    let tenancy = Tenancy::new(config);

    let tenant = tenancy
        .create("acme", "acme.example.com", "acme")
        .await
        .unwrap();
    assert_eq!(
        tenancy.database_url(&tenant),
        "sqlite:///data/acme.db",
        "the template's placeholder is replaced by the tenant id"
    );
}

#[laravel::test(app = create)]
async fn run_as_isolates_tenant_databases(app: Application) {
    let tenancy = app.resolve::<Tenancy>().await;
    let dir = std::env::temp_dir().join(format!(
        "rupirate-tenancy-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let acme = tenancy
        .create(
            "acme",
            "acme.example.com",
            &format!("sqlite://{}/acme.db?mode=rwc", dir.display()),
        )
        .await
        .unwrap();
    let beta = tenancy
        .create(
            "beta",
            "beta.example.com",
            &format!("sqlite://{}/beta.db?mode=rwc", dir.display()),
        )
        .await
        .unwrap();

    let create_notes = "CREATE TABLE notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)";

    tenancy
        .run_as(&acme, async {
            laravel::db::default_connection()
                .unwrap()
                .query(create_notes)
                .statement()
                .await
                .unwrap();
            create!(Note {
                body: "acme note".to_owned(),
            })
            .await
            .unwrap();
            let notes = Note::query().get().await.unwrap();
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].body, "acme note");
        })
        .await
        .unwrap();

    tenancy
        .run_as(&beta, async {
            laravel::db::default_connection()
                .unwrap()
                .query(create_notes)
                .statement()
                .await
                .unwrap();
            let notes = Note::query().get().await.unwrap();
            assert!(notes.is_empty(), "beta sees none of acme's notes");
            create!(Note {
                body: "beta note".to_owned(),
            })
            .await
            .unwrap();
            assert_eq!(Note::query().get().await.unwrap().len(), 1);
        })
        .await
        .unwrap();

    // acme's database is unchanged by beta's work.
    tenancy
        .run_as(&acme, async {
            let notes = Note::query().get().await.unwrap();
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].body, "acme note");
        })
        .await
        .unwrap();

    let _ = std::fs::remove_dir_all(&dir);
}

#[laravel::test(app = create_header)]
async fn middleware_identifies_tenant_by_header(app: Application) {
    let tenancy = app.resolve::<Tenancy>().await;
    tenancy
        .create("acme", "acme.example.com", "sqlite::memory:")
        .await
        .unwrap();

    app.get("/whoami")
        .header("X-Tenant", "acme")
        .await
        .assert_ok()
        .assert_see("acme");

    app.get("/whoami").await.assert_ok().assert_see("central");

    app.get("/whoami")
        .header("X-Tenant", "missing")
        .await
        .assert_not_found();
}

#[laravel::test(app = create)]
async fn cache_keys_are_scoped_per_tenant(app: Application) {
    use laravel::time::ToSpan;

    let tenancy = app.resolve::<Tenancy>().await;
    let tenant = tenancy
        .create("acme", "acme.example.com", "sqlite::memory:")
        .await
        .unwrap();

    let cache = TenantCache::new();
    assert_eq!(cache.key("dashboard"), "dashboard", "no tenant: no prefix");

    tenancy.initialize(&tenant).await.unwrap();
    assert_eq!(cache.key("dashboard"), "tenant:acme:dashboard");

    cache
        .put("dashboard", &"acme report", 10.minutes())
        .await
        .unwrap();
    assert_eq!(
        cache.get::<String>("dashboard").await.unwrap(),
        Some("acme report".to_owned())
    );
    assert!(
        laravel::cache::get::<String>("dashboard")
            .await
            .unwrap()
            .is_none(),
        "the unprefixed key holds nothing"
    );
    assert_eq!(
        laravel::cache::get::<String>("tenant:acme:dashboard")
            .await
            .unwrap(),
        Some("acme report".to_owned())
    );

    tenancy.forget(&tenant).await.unwrap();
    assert_eq!(cache.key("dashboard"), "dashboard");
}

#[laravel::test(app = create)]
async fn storage_paths_are_scoped_per_tenant(app: Application) {
    let tenancy = app.resolve::<Tenancy>().await;
    let tenant = tenancy
        .create("acme", "acme.example.com", "sqlite::memory:")
        .await
        .unwrap();

    let storage = TenantStorage::new("local", "tenants");
    assert_eq!(storage.path("invoices/1.pdf"), "invoices/1.pdf");

    tenancy.initialize(&tenant).await.unwrap();
    assert_eq!(
        storage.path("invoices/1.pdf"),
        "tenants/acme/invoices/1.pdf"
    );
    assert_eq!(
        storage.path("/leading/slash.txt"),
        "tenants/acme/leading/slash.txt"
    );
    assert_eq!(
        storage.path("../../outside.txt"),
        "tenants/acme/outside.txt"
    );
    assert_eq!(
        storage.path("invoices/../../../outside.txt"),
        "tenants/acme/outside.txt"
    );
    assert_eq!(storage.path("../"), "tenants/acme/");

    tenancy.forget(&tenant).await.unwrap();
    assert_eq!(storage.path("invoices/1.pdf"), "invoices/1.pdf");
}

#[laravel::test(app = create)]
async fn commands_create_list_and_dry_run_migrate(app: Application) {
    app.command("tenants:create acme acme.example.com --database=sqlite::memory:")
        .await
        .assert_successful()
        .assert_error_output_contains("Tenant `acme` created");

    app.command("tenants:list")
        .await
        .assert_successful()
        .assert_output_contains("acme")
        .assert_output_contains("acme.example.com");

    app.command("tenants:migrate --dry-run")
        .await
        .assert_successful()
        .assert_output_contains("migrate --database=tenant_acme --force");
}
