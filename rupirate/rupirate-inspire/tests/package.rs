use laravel::Application;
use laravel::testing::MakesHttpRequests;
use rupirate_inspire::InspireServiceProvider;

/// Minimal test application: testing env + the inspire provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(InspireServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn inspire_route_renders_a_quote(app: Application) {
    app.get("/inspire").await.assert_ok().assert_see("Inspire");
}

#[laravel::test(app = create)]
async fn quotes_service_is_registered(app: Application) {
    let quotes = app.resolve::<rupirate_inspire::Quotes>().await;
    assert!(!quotes.all().is_empty());
    assert!(quotes.header);
}
