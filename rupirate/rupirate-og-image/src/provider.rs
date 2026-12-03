use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::OgImageConfig;
use crate::og_image::OgImage;

/// Entry point for the og-image package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_og_image::OgImageServiceProvider);
/// })
/// ```
pub struct OgImageServiceProvider;

impl ServiceProvider for OgImageServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(OgImage::from_config(
                &app.config().section::<OgImageConfig>(),
            ))
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
