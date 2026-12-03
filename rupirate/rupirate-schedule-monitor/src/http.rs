use laravel::container::Inject;
use laravel::http::Json;

use crate::monitor::{ScheduleMonitor, TaskStatus};

/// Show every monitored task and its last run as JSON.
pub async fn index(monitor: Inject<ScheduleMonitor>) -> Json<Vec<TaskStatus>> {
    Json(monitor.status())
}
