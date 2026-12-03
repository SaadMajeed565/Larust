use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::QueryBuilderConfig;
use crate::service::QueryBuilderService;

/// Entry point for the query-builder package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_query_builder::QueryBuilderServiceProvider);
/// })
/// ```
pub struct QueryBuilderServiceProvider;

impl ServiceProvider for QueryBuilderServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(QueryBuilderService::new(
                &app.config().section::<QueryBuilderConfig>(),
            ))
        });
    }
}
