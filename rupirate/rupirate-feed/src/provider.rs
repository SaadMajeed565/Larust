use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::registry::FeedRegistry;

/// Entry point for the feed package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_feed::FeedServiceProvider);
/// })
/// ```
///
/// Then register feeds (e.g. in a `booted` hook) and they are served at
/// `GET /feed/{name}`:
///
/// ```ignore
/// app.resolve::<FeedRegistry>().await.register("blog", || {
///     Feed::new("My Blog", "Posts", "https://example.com").item(...)
/// });
/// ```
pub struct FeedServiceProvider;

impl ServiceProvider for FeedServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|_app| async move { Ok(FeedRegistry::new()) });

        app.routing().web(|route| {
            route.get("/feed/{name}", crate::http::show_feed);
        });
    }
}
