use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::InspireConfig;
use crate::quotes::Quotes;

/// Entry point for the inspire package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_inspire::InspireServiceProvider);
/// })
/// ```
pub struct InspireServiceProvider;

impl ServiceProvider for InspireServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Quotes::new(
                app.config().section::<InspireConfig>().header,
            ))
        });

        app.routing().web(|route| {
            route.get("/inspire", crate::quotes::inspire);
        });

        app.views()
            .namespace("inspire", laravel::embed!("resources/views"));

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
