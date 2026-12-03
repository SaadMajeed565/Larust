use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::ActivityLogConfig;
use crate::logger::ActivityLogger;

/// Entry point for the activity log package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_activitylog::ActivityLogServiceProvider);
/// })
/// ```
pub struct ActivityLogServiceProvider;

impl ServiceProvider for ActivityLogServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            let config = app.config().section::<ActivityLogConfig>();
            Ok(ActivityLogger::new(
                config.default_log.clone(),
                config.retention_days,
            ))
        });

        app.migrations()
            .add(laravel::db::migrations!("database/migrations"));

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
