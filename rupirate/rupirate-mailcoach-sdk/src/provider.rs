use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::client::Mailcoach;
use crate::config::MailcoachSdkConfig;

/// Entry point for the Mailcoach SDK package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_mailcoach_sdk::MailcoachSdkServiceProvider);
/// })
/// ```
///
/// Then inject `Mailcoach` wherever it is needed.
pub struct MailcoachSdkServiceProvider;

impl ServiceProvider for MailcoachSdkServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            let config = app.config().section::<MailcoachSdkConfig>();
            Ok(Mailcoach::new(config.token.clone(), config.url.clone()))
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
