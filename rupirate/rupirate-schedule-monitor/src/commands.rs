use laravel::console::Console;
use laravel::container::Inject;

use crate::monitor::ScheduleMonitor;

/// List every monitored task with its last run.
#[laravel::console::command("schedule-monitor:list")]
pub async fn list(
    console: &mut Console,
    monitor: Inject<ScheduleMonitor>,
) -> laravel::Result<()> {
    let status = monitor.status();
    if status.is_empty() {
        console.line("No scheduled tasks have run yet.");
        return Ok(());
    }
    let rows: Vec<[String; 4]> = status
        .iter()
        .map(|task| {
            [
                task.name.clone(),
                task.last_status
                    .map(|s| format!("{s:?}"))
                    .unwrap_or_else(|| "-".to_string()),
                task.last_run_seconds_ago
                    .map(|s| format!("{s}s ago"))
                    .unwrap_or_else(|| "never".to_string()),
                task.last_duration_ms
                    .map(|ms| format!("{ms}ms"))
                    .unwrap_or_else(|| "-".to_string()),
            ]
        })
        .collect();
    console.table(
        ["Task", "Last status", "Last run", "Duration"],
        rows.iter().map(|row| row.clone()),
    );
    Ok(())
}

/// Check for failing or overdue tasks; exits non-zero when any are found.
#[laravel::console::command("schedule-monitor:check")]
pub async fn check(
    console: &mut Console,
    monitor: Inject<ScheduleMonitor>,
) -> laravel::Result<()> {
    let issues = monitor.check();
    if issues.is_empty() {
        console.success("All monitored tasks are healthy.");
        Ok(())
    } else {
        for issue in &issues {
            console.error(&issue.describe());
        }
        Err(laravel::Error::msg(format!(
            "{} monitored task(s) need attention",
            issues.len()
        )))
    }
}
