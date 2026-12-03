use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::PermissionConfig;
use crate::permissions::Permissions;

/// Entry point for the permission package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_permission::PermissionServiceProvider);
/// })
/// ```
pub struct PermissionServiceProvider;

impl ServiceProvider for PermissionServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Permissions::new(
                app.config()
                    .section::<PermissionConfig>()
                    .default_guard
                    .clone(),
            ))
        });

        app.migrations()
            .add(laravel::db::migrations!("database/migrations"));

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
