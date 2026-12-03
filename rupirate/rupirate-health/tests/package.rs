use laravel::testing::MakesConsoleRequests;
use laravel::testing::MakesHttpRequests;
use laravel::Application;
use rupirate_health::{Check, CheckResult, Health, HealthServiceProvider, HealthStatus};

/// Minimal test application: testing env, in-memory SQLite, a writable
/// temp dir, and the health provider.
fn create() -> Application {
    let dir = std::env::temp_dir().join("rupirate-health-test-app");
    std::fs::create_dir_all(&dir).unwrap();
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("HEALTH_DISK_PATH", dir.to_string_lossy())
        .refresh_database()
        .with_providers(|providers| {
            providers.add(HealthServiceProvider);
        })
        .create()
}

/// A check that always passes, for the route/command tests.
struct PassingCheck;
impl Check for PassingCheck {
    fn name(&self) -> &str {
        "passing"
    }
    fn run(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = CheckResult> + Send + '_>> {
        Box::pin(async move { CheckResult::ok("passing", "Always fine.") })
    }
}

#[laravel::test(app = create)]
async fn health_route_reports_ok(app: Application) {
    let health = app.resolve::<Health>().await;
    health.register(PassingCheck);
    let response = app.get("/health").await;
    response.assert_ok();
    let report: serde_json::Value = serde_json::from_str(&response.text()).unwrap();
    assert_eq!(report["status"], "ok");
    let names: Vec<&str> = report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"database"));
    assert!(names.contains(&"writable-directory"));
    assert!(names.contains(&"passing"));
}

#[laravel::test(app = create)]
async fn health_command_passes(app: Application) {
    app.command("health:check").await.assert_successful();
}

#[laravel::test(app = create)]
async fn failing_check_makes_report_failed(app: Application) {
    struct FailingCheck;
    impl Check for FailingCheck {
        fn name(&self) -> &str {
            "failing"
        }
        fn run(
            &self,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = CheckResult> + Send + '_>> {
            Box::pin(async move { CheckResult::failed("failing", "Broken on purpose.") })
        }
    }
    let health = app.resolve::<Health>().await;
    health.register(FailingCheck);
    let report = health.run_all().await;
    assert_eq!(report.status, HealthStatus::Failed);
    assert!(!report.is_healthy());
    assert!(health.run("failing").await.is_some());
    assert!(health.run("nope").await.is_none());
    assert_eq!(app.get("/health").await.status(), 503);
}
