use std::time::{Duration, SystemTime};

use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::Application;
use rupirate_schedule_monitor::{
    MonitorIssue, RunStatus, ScheduleMonitor, ScheduleMonitorConfig, ScheduleMonitorServiceProvider,
};

/// Minimal test application: testing env + the schedule-monitor provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(ScheduleMonitorServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn monitor_service_is_registered(app: Application) {
    let monitor = app.resolve::<ScheduleMonitor>().await;
    assert!(monitor.task_names().is_empty());
    assert!(monitor.check().is_empty());
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<ScheduleMonitorConfig>();
    assert_eq!(config.grace_minutes, 60);
    assert_eq!(config.retention_runs, 50);
}

#[laravel::test(app = create)]
async fn started_runs_are_recorded(app: Application) {
    // TaskInfo / the scheduler events are #[non_exhaustive], so tests
    // cannot fabricate them; the same recording code runs here through
    // the primitive entry point the listeners delegate to.
    let monitor = app.resolve::<ScheduleMonitor>().await;
    monitor.record_started("emails:send", "* * * * *", SystemTime::now());

    let last = monitor.last_run("emails:send").expect("run recorded");
    assert_eq!(last.status, RunStatus::Started);
    assert_eq!(
        monitor.status()[0].expression,
        "* * * * *",
        "expression recorded"
    );
}

#[laravel::test(app = create)]
async fn status_route_reports_recorded_runs(app: Application) {
    let monitor = app.resolve::<ScheduleMonitor>().await;
    monitor.record_finished_outcome(
        "reports:daily",
        RunStatus::Finished,
        Some(0),
        None,
        250,
        SystemTime::now(),
    );

    app.get("/schedule-monitor")
        .await
        .assert_ok()
        .assert_json_path("0.name", "reports:daily")
        .assert_json_path("0.last_duration_ms", 250);
}

#[laravel::test(app = create)]
async fn list_command_shows_tasks(app: Application) {
    let monitor = app.resolve::<ScheduleMonitor>().await;
    monitor.record_finished_outcome(
        "emails:send",
        RunStatus::Finished,
        Some(0),
        None,
        120,
        SystemTime::now(),
    );

    app.command("schedule-monitor:list")
        .await
        .assert_successful()
        .assert_output_contains("emails:send");
}

#[laravel::test(app = create)]
async fn check_command_fails_when_a_task_is_overdue(app: Application) {
    let monitor = app.resolve::<ScheduleMonitor>().await;
    monitor.set_grace("reports:daily", Duration::from_secs(60));
    monitor.record_finished_outcome(
        "reports:daily",
        RunStatus::Finished,
        Some(0),
        None,
        500,
        SystemTime::now() - Duration::from_secs(3600),
    );

    // The monitor sees the overdue task directly…
    let issues = monitor.check();
    assert_eq!(issues.len(), 1);
    assert!(matches!(issues[0], MonitorIssue::Overdue { .. }));

    // …and the command exits non-zero.
    app.command("schedule-monitor:check")
        .await
        .assert_failed()
        .assert_error_output_contains("reports:daily");
}

#[laravel::test(app = create)]
async fn check_command_succeeds_when_healthy(app: Application) {
    let monitor = app.resolve::<ScheduleMonitor>().await;
    monitor.record_finished_outcome(
        "emails:send",
        RunStatus::Finished,
        Some(0),
        None,
        120,
        SystemTime::now(),
    );

    app.command("schedule-monitor:check")
        .await
        .assert_successful()
        .assert_error_output_contains("healthy");
}
