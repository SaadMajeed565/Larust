use laravel::Application;
use laravel::testing::MakesConsoleRequests;
use rupirate_pdf::{PdfConfig, PdfRenderer, PdfServiceProvider};

/// Minimal test application: testing env + the pdf provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(PdfServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn pdf_renderer_is_registered(app: Application) {
    let renderer = app.resolve::<PdfRenderer>().await;
    assert_eq!(renderer.chrome_path(), "chromium");
    assert_eq!(renderer.paper_size(), "A4");
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<PdfConfig>();
    assert_eq!(config.chrome_path, "chromium");
    assert_eq!(config.paper_size, "A4");
    assert!(!config.landscape);
    assert_eq!(config.timeout_secs, 30);
}

#[laravel::test(app = create)]
async fn pdf_builder_keeps_renderer_defaults(app: Application) {
    let renderer = app.resolve::<PdfRenderer>().await;
    let pdf = renderer.html("<h1>Hi</h1>").paper_size("A4");
    assert!(pdf.unsupported_options().is_empty());
    let args = pdf.command_args(
        std::path::Path::new("/tmp/out.pdf"),
        "file:///tmp/in.html",
    );
    assert!(args.contains(&"--print-to-pdf=/tmp/out.pdf".to_string()));
}

#[laravel::test(app = create)]
async fn make_command_fails_clearly_without_a_browser(app: Application) {
    // This environment has no usable headless browser (the only Chrome
    // present is a policy-locked managed build), so the command must fail
    // with a clear message rather than hanging or panicking.
    app.command("pdf:make https://example.com --output /tmp/rupirate-pdf-test.pdf")
        .await
        .assert_failed()
        .assert_error_output_contains("browser");
}
