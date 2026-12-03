use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::{DataConfig, DataService};

/// Entry point for the data package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_data::DataServiceProvider);
/// })
/// ```
pub struct DataServiceProvider;

impl ServiceProvider for DataServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(DataService::new(
                app.config().section::<DataConfig>().clone(),
            ))
        });
    }
}
