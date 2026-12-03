use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::ScheduleMonitorConfig;
use crate::monitor::{listeners, ScheduleMonitor};

/// Entry point for the schedule-monitor package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_schedule_monitor::ScheduleMonitorServiceProvider);
/// })
/// ```
///
/// The provider listens for the scheduler's task events and records every
/// run in the [`ScheduleMonitor`] service.
pub struct ScheduleMonitorServiceProvider;

impl ServiceProvider for ScheduleMonitorServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(ScheduleMonitor::new(
                &app.config().section::<ScheduleMonitorConfig>(),
            ))
        });

        app.events().listen(listeners::starting);
        app.events().listen(listeners::finished);
        app.events().listen(listeners::skipped);
        app.events().listen(listeners::failed);

        app.routing().web(|route| {
            route.get("/schedule-monitor", crate::http::index);
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
