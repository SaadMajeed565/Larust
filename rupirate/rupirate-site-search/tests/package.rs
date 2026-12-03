use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::Application;
use rupirate_site_search::{Document, SiteSearch, SiteSearchConfig, SiteSearchServiceProvider};

/// Minimal test application: testing env + the site-search provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(SiteSearchServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn site_search_service_is_registered(app: Application) {
    let search = app.resolve::<SiteSearch>().await;
    assert!(search.is_empty());
    assert_eq!(search.title_boost(), 3);
    assert_eq!(search.results_limit(), 10);
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<SiteSearchConfig>();
    assert_eq!(config.title_boost, 3);
    assert_eq!(config.results_limit, 10);
    assert_eq!(config.min_term_length, 2);
}

#[laravel::test(app = create)]
async fn search_route_returns_ranked_results(app: Application) {
    let search = app.resolve::<SiteSearch>().await;
    search.index(Document::new(
        "1",
        "Rust basics",
        "Learn the Rust language.",
        "/rust",
    ));
    search.index(Document::new(
        "2",
        "Laravel Rust",
        "Laravel, now in Rust.",
        "/laravel",
    ));
    search.index(Document::new(
        "3",
        "Cooking",
        "Rustic bread and Rust ovens.",
        "/cooking",
    ));

    app.get("/search?q=rust")
        .await
        .assert_ok()
        .assert_json_path("0.document.id", "2")
        .assert_json_path("1.document.id", "1")
        .assert_json_path("2.document.id", "3");
}

#[laravel::test(app = create)]
async fn search_route_returns_nothing_for_unknown_terms(app: Application) {
    let search = app.resolve::<SiteSearch>().await;
    search.index(Document::new("1", "Rust basics", "Learn Rust.", "/rust"));

    let response = app.get("/search?q=zzzznothing").await;
    response.assert_ok();
    assert_eq!(response.json().as_array().unwrap().len(), 0);
}

#[laravel::test(app = create)]
async fn stats_and_clear_commands_work(app: Application) {
    let search = app.resolve::<SiteSearch>().await;
    search.index(Document::new("1", "Rust basics", "Learn Rust.", "/rust"));

    app.command("site-search:stats")
        .await
        .assert_successful()
        .assert_output_contains("1 document(s)");

    app.command("site-search:clear")
        .await
        .assert_successful()
        .assert_error_output_contains("cleared");
    assert!(search.is_empty());
}
