use laravel::http::client;
use laravel::testing::MakesHttpRequests;
use laravel::Application;
use rupirate_analytics::{Analytics, AnalyticsPeriod, AnalyticsServiceProvider};
use serde_json::json;

/// Minimal test application: testing env, GA4 credentials, and the
/// analytics provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("ANALYTICS_PROPERTY_ID", "123456789")
        .with_env("ANALYTICS_ACCESS_TOKEN", "test-token")
        .with_providers(|providers| {
            providers.add(AnalyticsServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn fetch_visitors_and_page_views_via_fake(app: Application) {
    let _http = client::fake().with(
        "analyticsdata.googleapis.com/*",
        client::response().json(json!({
            "rows": [
                { "dimensionValues": [{ "value": "20261201" }],
                  "metricValues": [{ "value": "120" }, { "value": "340" }] },
                { "dimensionValues": [{ "value": "20261202" }],
                  "metricValues": [{ "value": "98" }, { "value": "210" }] },
            ],
        })),
    );

    let analytics = app.resolve::<Analytics>().await;
    let rows = analytics
        .fetch_visitors_and_page_views(&AnalyticsPeriod::days(7))
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].date, "2026-12-01");
    assert_eq!(rows[0].visitors, 120);
    assert_eq!(rows[0].page_views, 340);

    let (visitors, page_views) = analytics
        .fetch_total_visitors_and_page_views(&AnalyticsPeriod::days(7))
        .await
        .unwrap();
    assert_eq!((visitors, page_views), (218, 550));
}

#[laravel::test(app = create)]
async fn fetch_pages_and_referrers_via_fake(app: Application) {
    let _http = client::fake().with(
        "analyticsdata.googleapis.com/*",
        client::response().json(json!({
            "rows": [
                { "dimensionValues": [{ "value": "/pricing" }, { "value": "Pricing" }],
                  "metricValues": [{ "value": "512" }] },
            ],
        })),
    );

    let analytics = app.resolve::<Analytics>().await;
    let pages = analytics
        .fetch_most_visited_pages(&AnalyticsPeriod::month(), 10)
        .await
        .unwrap();
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].path, "/pricing");
    assert_eq!(pages[0].views, 512);
}

#[laravel::test(app = create)]
async fn unconfigured_analytics_errors(_app: Application) {
    let analytics = Analytics::new("", "", "https://analyticsdata.googleapis.com/v1beta");
    let err = analytics
        .fetch_visitors_and_page_views(&AnalyticsPeriod::week())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("not configured"));
}

#[laravel::test(app = create)]
async fn non_numeric_property_id_is_rejected(_app: Application) {
    let analytics = Analytics::new(
        "../evil",
        "token",
        "https://analyticsdata.googleapis.com/v1beta",
    );
    let err = analytics
        .fetch_visitors_and_page_views(&AnalyticsPeriod::week())
        .await
        .unwrap_err();
    assert!(err.to_string().contains("must be numeric"));
}
