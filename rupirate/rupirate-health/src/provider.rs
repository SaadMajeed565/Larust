use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::checks::{DatabaseCheck, WritableDirectoryCheck};
use crate::config::HealthConfig;
use crate::health::Health;

/// Entry point for the health package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_health::HealthServiceProvider);
/// })
/// ```
///
/// Serves `GET /health` (JSON, `200` healthy / `503` failing) and
/// provides `health:check`. Register extra checks on the `Health`
/// service; the provider registers the database and writable-directory
/// checks by default.
pub struct HealthServiceProvider;

impl ServiceProvider for HealthServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            let config = app.config().section::<HealthConfig>();
            let health = Health::new();
            if config.check_database {
                health.register(DatabaseCheck);
            }
            health.register(WritableDirectoryCheck::new(config.disk_path.clone()));
            Ok(health)
        });

        app.routing().web(|route| {
            route.get("/health", crate::http::show_health);
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
