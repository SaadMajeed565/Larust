use laravel::Application;
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use rupirate_sitemap::{Sitemap, SitemapConfig, SitemapServiceProvider, Url};

/// Minimal test application: testing env + the sitemap provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(SitemapServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn sitemap_service_is_registered(app: Application) {
    let sitemap = app.resolve::<Sitemap>().await;
    assert_eq!(sitemap.base_url(), "http://localhost");
    assert!(sitemap.is_empty());
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<SitemapConfig>();
    assert_eq!(config.base_url, "http://localhost");
    assert_eq!(config.default_changefreq, "weekly");
    assert_eq!(config.path, "public/sitemap.xml");
}

#[laravel::test(app = create)]
async fn sitemap_route_serves_xml(app: Application) {
    let sitemap = app.resolve::<Sitemap>().await;
    sitemap.add_url_mut("/about");
    sitemap.add_mut(Url::new("http://localhost/pricing").priority(0.9));

    app.get("/sitemap.xml")
        .await
        .assert_ok()
        .assert_header("content-type", "application/xml")
        .assert_see("http://localhost/about")
        .assert_see("http://localhost/pricing")
        .assert_see("<priority>0.9</priority>");
}

#[laravel::test(app = create)]
async fn generate_command_writes_the_file(app: Application) {
    let sitemap = app.resolve::<Sitemap>().await;
    sitemap.add_url_mut("/");
    sitemap.add_url_mut("/about");

    let dir = std::env::temp_dir().join(format!(
        "rupirate-sitemap-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let output = dir.join("sitemap.xml");
    app.command(&format!(
        "sitemap:generate --output {}",
        output.display()
    ))
    .await
    .assert_successful()
    .assert_error_output_contains("Sitemap written");

    let xml = std::fs::read_to_string(&output).unwrap();
    assert!(xml.contains("<loc>http://localhost/</loc>"));
    assert!(xml.contains("<loc>http://localhost/about</loc>"));
    std::fs::remove_dir_all(&dir).unwrap();
}
