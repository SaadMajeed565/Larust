use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::HoneypotConfig;
use crate::honeypot::Honeypot;

/// Entry point for the honeypot package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_honeypot::HoneypotServiceProvider);
/// })
/// ```
///
/// Then include `honeypot.render()` in your forms and attach the
/// `validate_honeypot` middleware to the routes that accept them.
pub struct HoneypotServiceProvider;

impl ServiceProvider for HoneypotServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(
            |app| async move { Ok(Honeypot::new(app.config().section::<HoneypotConfig>())) },
        );
    }
}
