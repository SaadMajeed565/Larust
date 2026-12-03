use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::SitemapConfig;
use crate::sitemap::Sitemap;

/// Entry point for the sitemap package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_sitemap::SitemapServiceProvider);
/// })
/// ```
///
/// A `GET /sitemap.xml` route serves the sitemap built from the
/// [`Sitemap`] service.
pub struct SitemapServiceProvider;

impl ServiceProvider for SitemapServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Sitemap::from_config(
                &app.config().section::<SitemapConfig>(),
            ))
        });

        app.routing().web(|route| {
            route.get("/sitemap.xml", crate::http::index);
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
