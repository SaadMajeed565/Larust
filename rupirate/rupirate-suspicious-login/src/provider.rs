use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::SuspiciousLoginConfig;
use crate::suspicious_login::SuspiciousLogin;

/// Entry point for the suspicious-login package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_suspicious_login::SuspiciousLoginServiceProvider);
/// })
/// ```
///
/// Then call `check_and_record` from your login handler after a
/// successful login (there is no framework login event to hook into).
pub struct SuspiciousLoginServiceProvider;

impl ServiceProvider for SuspiciousLoginServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(SuspiciousLogin::new(
                &app.config().section::<SuspiciousLoginConfig>(),
            ))
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
