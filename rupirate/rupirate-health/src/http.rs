//! The `GET /health` handler.

use laravel::container::Inject;
use laravel::http::Response;

use crate::checks::HealthStatus;
use crate::health::Health;

/// Run every check and return the report as JSON: `200` when healthy,
/// `503` when any check fails.
pub async fn show_health(health: Inject<Health>) -> laravel::Result<Response> {
    let report = health.run_all().await;
    let status = if report.status == HealthStatus::Failed {
        503u16
    } else {
        200u16
    };
    let body = serde_json::to_string(&report)?;
    Ok(Response::new(body)
        .with_status(status)
        .with_header("content-type", "application/json"))
}
