use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::ResponseCacheConfig;
use crate::response_cache::ResponseCache;

/// Entry point for the response-cache package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_response_cache::ResponseCacheServiceProvider);
/// })
/// ```
///
/// Then add the middleware in `src/app.rs` (providers cannot register
/// middleware themselves):
///
/// ```ignore
/// Application::configure().with_middleware(|middleware, _| {
///     middleware.web(|web| {
///         web.append(rupirate_response_cache::cache_response);
///     });
/// })
/// ```
pub struct ResponseCacheServiceProvider;

impl ServiceProvider for ResponseCacheServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(ResponseCache::new(
                &app.config().section::<ResponseCacheConfig>(),
            ))
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
