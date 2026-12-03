use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::PackageToolsConfig;
use crate::package_tools::PackageTools;

/// Entry point for the package-tools package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_package_tools::PackageToolsServiceProvider);
/// })
/// ```
pub struct PackageToolsServiceProvider;

impl ServiceProvider for PackageToolsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(PackageTools::new(
                &app.config().section::<PackageToolsConfig>(),
            ))
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
