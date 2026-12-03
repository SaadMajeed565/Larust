use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::ScoutConfig;
use crate::framework::{AlgoliaFrameworkEngine, AlgoliaSettings};
use crate::scout::Scout;

/// Entry point for the scout package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_scout::ScoutServiceProvider);
/// })
/// ```
///
/// It registers the [`Scout`] service on the engine `SCOUT_DRIVER` names
/// (default: the in-memory collection engine), the `algolia` engine for the
/// framework's own `laravel::search`, and the `scout:*` commands.
pub struct ScoutServiceProvider;

impl ServiceProvider for ScoutServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(
            |app| async move { Scout::from_config(app.config().section::<ScoutConfig>()) },
        );

        // The one driver the framework doesn't ship. The factory prefers the
        // settings the app passed with `EngineConfig::custom("algolia")` and
        // falls back to the scout config.
        app.search()
            .extend("algolia", |app, definition| async move {
                let settings = definition.settings::<AlgoliaSettings>().ok();
                let (app_id, api_key) = match settings {
                    Some(settings) => (settings.app_id.clone(), settings.api_key.clone()),
                    None => {
                        let config = app.config().section::<ScoutConfig>();
                        (
                            config.algolia_app_id.clone(),
                            config.algolia_api_key.clone(),
                        )
                    }
                };
                Ok(AlgoliaFrameworkEngine::new(app_id, api_key))
            });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
