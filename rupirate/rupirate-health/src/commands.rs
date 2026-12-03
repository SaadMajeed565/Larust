use laravel::console::Console;
use laravel::container::Inject;

use crate::checks::HealthStatus;
use crate::health::Health;

/// Run every health check and print the results.
#[laravel::console::command("health:check")]
pub async fn check(console: &mut Console, health: Inject<Health>) -> laravel::Result<()> {
    let report = health.run_all().await;
    for result in &report.results {
        let status = match result.status {
            HealthStatus::Ok => "OK",
            HealthStatus::Warning => "WARNING",
            HealthStatus::Failed => "FAILED",
        };
        console.line(&format!("{}: {} — {}", result.name, status, result.message));
    }
    if report.status == HealthStatus::Failed {
        return Err(laravel::Error::msg("One or more health checks failed."));
    }
    console.line("All health checks passed.");
    Ok(())
}
