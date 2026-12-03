use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::TranslatableConfig;
use crate::translatable::TranslatableService;

/// Entry point for the translatable package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_translatable::TranslatableServiceProvider);
/// })
/// ```
pub struct TranslatableServiceProvider;

impl ServiceProvider for TranslatableServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(TranslatableService::new(
                &app.config().section::<TranslatableConfig>(),
            ))
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
