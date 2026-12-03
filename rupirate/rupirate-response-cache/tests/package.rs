use std::sync::atomic::{AtomicU64, Ordering};

use laravel::container::Inject;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::Application;
use rupirate_response_cache::{
    cache_response, ResponseCache, ResponseCacheConfig, ResponseCacheServiceProvider,
};

#[derive(Default)]
struct Counter(AtomicU64);

async fn counted(counter: Inject<Counter>) -> String {
    format!("{}", counter.0.fetch_add(1, Ordering::SeqCst) + 1)
}

/// Minimal test application: testing env + the response-cache provider,
/// the middleware on the `web` group, and a counting `/counted` route.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(ResponseCacheServiceProvider);
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(cache_response);
            });
        })
        .with_services(|app| {
            app.instance(Counter::default());
            app.routing().web(|route| {
                route.get("/counted", counted);
            });
        })
        .create()
}

#[laravel::test(app = create)]
async fn response_cache_service_is_registered(app: Application) {
    let cache = app.resolve::<ResponseCache>().await;
    assert!(cache.is_enabled());
    assert_eq!(cache.ttl(), std::time::Duration::from_secs(3600));
    assert!(cache.adds_cache_header());
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<ResponseCacheConfig>();
    assert!(config.enabled);
    assert_eq!(config.ttl_secs, 3600);
    assert_eq!(config.prefix, "response-cache");
    assert_eq!(config.max_body_bytes, 16_777_216);
}

#[laravel::test(app = create)]
async fn second_request_is_served_from_cache(app: Application) {
    app.get("/counted")
        .await
        .assert_ok()
        .assert_see("1")
        .assert_header("x-cache", "MISS");
    // The handler does not run again: still "1", now a HIT.
    app.get("/counted")
        .await
        .assert_ok()
        .assert_see("1")
        .assert_header("x-cache", "HIT");
}

#[laravel::test(app = create)]
async fn query_strings_share_one_entry(app: Application) {
    // M11 (QA): the query string is excluded from the cache key, so
    // two URLs differing only in their query string are the SAME
    // entry. Query strings can carry secrets (password-reset links,
    // signed URLs) that must never persist in the cache table.
    app.get("/counted?x=1")
        .await
        .assert_ok()
        .assert_see("1")
        .assert_header("x-cache", "MISS");
    app.get("/counted?x=1")
        .await
        .assert_ok()
        .assert_see("1")
        .assert_header("x-cache", "HIT");
    // A different query string is the same entry: served from cache,
    // the handler does not run again.
    app.get("/counted?x=2")
        .await
        .assert_ok()
        .assert_see("1")
        .assert_header("x-cache", "HIT");
    // A secret in the query string is still served from the same entry
    // and never becomes part of the cache key.
    app.get("/counted?token=CANARY_SECRET_TOKEN")
        .await
        .assert_ok()
        .assert_see("1")
        .assert_header("x-cache", "HIT");
}

#[laravel::test(app = create)]
async fn clear_command_empties_the_cache(app: Application) {
    app.get("/counted").await.assert_ok().assert_see("1");
    app.get("/counted").await.assert_ok().assert_see("1");
    app.command("response-cache:clear")
        .await
        .assert_successful()
        .assert_error_output_contains("cleared");
    // The handler runs again after the clear.
    app.get("/counted")
        .await
        .assert_ok()
        .assert_see("2")
        .assert_header("x-cache", "MISS");
}
