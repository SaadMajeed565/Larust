use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::MissingPageRedirectorConfig;
use crate::redirector::Redirector;

/// Entry point for the missing-page redirector package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_missing_page_redirector::MissingPageRedirectorServiceProvider);
/// })
/// ```
///
/// Then attach the `redirect_missing_pages` middleware to the routes
/// (or route groups) whose 404s should be redirected.
pub struct MissingPageRedirectorServiceProvider;

impl ServiceProvider for MissingPageRedirectorServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            let config = app.config().section::<MissingPageRedirectorConfig>();
            Ok(Redirector::from_json(&config.rules))
        });

        app.migrations()
            .add(laravel::db::migrations!("database/migrations"));

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
