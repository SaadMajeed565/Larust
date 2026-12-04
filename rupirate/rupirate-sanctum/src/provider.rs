use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::SanctumConfig;
use crate::Sanctum;

/// Entry point for the sanctum package.
///
/// Install it in an application with:
///
/// ```no_run
/// use laravel::Application;
///
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_sanctum::SanctumServiceProvider);
/// });
/// ```
///
/// The provider registers the `Sanctum` singleton, the
/// `sanctum:prune-expired` command, and the `personal_access_tokens`
/// table migration. The guard is per user type, so the application
/// registers it as a service itself (see [`crate::SanctumGuard`]).
pub struct SanctumServiceProvider;

impl ServiceProvider for SanctumServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Sanctum::new(
                app.config().section::<SanctumConfig>().clone(),
            ))
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));

        app.migrations()
            .add(laravel::db::migrations!("database/migrations"));
    }
}
