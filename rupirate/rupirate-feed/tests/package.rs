use chrono::{TimeZone, Utc};
use laravel::testing::MakesHttpRequests;
use laravel::Application;
use rupirate_feed::{Feed, FeedItem, FeedRegistry, FeedServiceProvider};

/// Minimal test application: testing env and the feed provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(FeedServiceProvider);
        })
        .create()
}

fn blog_feed() -> Feed {
    let at = Utc.with_ymd_and_hms(2026, 12, 2, 11, 5, 38).unwrap();
    Feed::new("My Blog", "Posts & news", "https://example.com").item(
        FeedItem::new("post-1", "Hello World", "https://example.com/hello")
            .summary("First post")
            .content("<p>Hello</p>")
            .author("Taylor")
            .updated(at)
            .published(at),
    )
}

#[laravel::test(app = create)]
async fn feed_route_serves_rss_by_default(app: Application) {
    let registry = app.resolve::<FeedRegistry>().await;
    registry.register("blog", blog_feed);
    app.get("/feed/blog")
        .await
        .assert_ok()
        .assert_see("Hello World")
        .assert_see("Wed, 02 Dec 2026 11:05:38 GMT");
}

#[laravel::test(app = create)]
async fn feed_route_serves_atom_and_json(app: Application) {
    let registry = app.resolve::<FeedRegistry>().await;
    registry.register("blog", blog_feed);
    app.get("/feed/blog?format=atom")
        .await
        .assert_ok()
        .assert_see("2026-12-02T11:05:38+00:00");
    let response = app.get("/feed/blog?format=json").await;
    response.assert_ok();
    let parsed: serde_json::Value = serde_json::from_str(&response.text()).unwrap();
    assert_eq!(parsed["version"], "https://jsonfeed.org/version/1.1");
    assert_eq!(parsed["items"][0]["title"], "Hello World");
}

#[laravel::test(app = create)]
async fn unknown_feed_is_404(app: Application) {
    app.get("/feed/nope").await.assert_not_found();
}
