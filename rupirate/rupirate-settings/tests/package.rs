use laravel::testing::MakesConsoleRequests;
use laravel::Application;
use rupirate_settings::{Settings, SettingsServiceProvider};
use serde::{Deserialize, Serialize};

/// Minimal test application: testing env, an in-memory SQLite database
/// (migrated fresh per test), and the settings provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .refresh_database()
        .with_providers(|providers| {
            providers.add(SettingsServiceProvider);
        })
        .create()
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct MailFrom {
    name: String,
    address: String,
}

#[laravel::test(app = create)]
async fn settings_round_trip_typed_values(app: Application) {
    let settings = app.resolve::<Settings>().await;

    settings.set("site.name", "Acme").await.unwrap();
    settings.set("site.users", 42).await.unwrap();
    settings.set("site.open", true).await.unwrap();
    settings
        .set(
            "mail.from",
            MailFrom {
                name: "Acme".into(),
                address: "hi@acme.test".into(),
            },
        )
        .await
        .unwrap();

    assert_eq!(
        settings.get::<String>("site.name").await.unwrap(),
        Some("Acme".to_owned())
    );
    assert_eq!(settings.get::<i64>("site.users").await.unwrap(), Some(42));
    assert_eq!(settings.get::<bool>("site.open").await.unwrap(), Some(true));
    assert_eq!(
        settings.get::<MailFrom>("mail.from").await.unwrap(),
        Some(MailFrom {
            name: "Acme".into(),
            address: "hi@acme.test".into()
        })
    );
    assert_eq!(settings.get::<String>("missing").await.unwrap(), None);
    assert_eq!(
        settings
            .get_or("missing", "fallback".to_owned())
            .await
            .unwrap(),
        "fallback"
    );
    assert!(settings.has("site.name").await.unwrap());
    assert!(!settings.has("missing").await.unwrap());
}

#[laravel::test(app = create)]
async fn settings_forget_and_prefix(app: Application) {
    let settings = app.resolve::<Settings>().await;

    settings.set("mail.from", "a@example.com").await.unwrap();
    settings.set("mail.host", "smtp").await.unwrap();
    settings.set("site.name", "Acme").await.unwrap();

    assert!(settings.forget("mail.from").await.unwrap());
    assert!(!settings.forget("mail.from").await.unwrap());

    let mail = settings.all_with_prefix("mail.").await.unwrap();
    assert_eq!(mail.len(), 1);
    assert!(mail.contains_key("mail.host"));

    assert_eq!(settings.forget_with_prefix("mail.").await.unwrap(), 1);
    assert_eq!(settings.all().await.unwrap().len(), 1);
}

#[laravel::test(app = create)]
async fn settings_wrong_type_and_bad_key_are_errors(app: Application) {
    let settings = app.resolve::<Settings>().await;

    settings.set("n", 7).await.unwrap();
    assert!(settings.get::<String>("n").await.is_err());
    assert!(settings.set("bad key", 1).await.is_err());
    assert!(settings.get::<String>("bad key").await.is_err());
}

#[laravel::test(app = create)]
async fn settings_cache_stays_fresh(app: Application) {
    let settings = app.resolve::<Settings>().await;

    settings.set("k", "v1").await.unwrap();
    assert_eq!(settings.all().await.unwrap().len(), 1);
    settings.set("k", "v2").await.unwrap();
    assert_eq!(
        settings.get::<String>("k").await.unwrap(),
        Some("v2".to_owned())
    );
    settings.clear_cache();
    assert_eq!(
        settings.get::<String>("k").await.unwrap(),
        Some("v2".to_owned())
    );
}

#[laravel::test(app = create)]
async fn settings_commands_work(app: Application) {
    app.command("settings:set site.name Acme")
        .await
        .assert_successful()
        .assert_error_output_contains("Setting `site.name` stored.");
    app.command("settings:set site.users 42")
        .await
        .assert_successful();
    app.command("settings:get site.name")
        .await
        .assert_successful()
        .assert_output_contains("\"Acme\"");
    app.command("settings:get site.users")
        .await
        .assert_successful()
        .assert_output_contains("42");
    app.command("settings:list")
        .await
        .assert_successful()
        .assert_output_contains("site.name = \"Acme\"");
    app.command("settings:forget site.users")
        .await
        .assert_successful()
        .assert_error_output_contains("Setting `site.users` deleted.");
    app.command("settings:get site.users")
        .await
        .assert_successful()
        .assert_error_output_contains("Setting `site.users` is not set.");
}
