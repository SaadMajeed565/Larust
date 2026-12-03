use laravel::Application;
use laravel::testing::MakesConsoleRequests;
use rupirate_og_image::{OgImage, OgImageConfig, OgImageServiceProvider};

/// Minimal test application: testing env + the og-image provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(OgImageServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn og_image_service_is_registered(app: Application) {
    let og = app.resolve::<OgImage>().await;
    assert_eq!(og.get_width(), 1200);
    assert_eq!(og.get_height(), 630);
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<OgImageConfig>();
    assert_eq!(config.width, 1200);
    assert_eq!(config.height, 630);
    assert_eq!(config.background, "#1a1a2e");
    assert_eq!(config.format, "png");
}

#[laravel::test(app = create)]
async fn svg_rendering_needs_no_font(app: Application) {
    let og = (*app.resolve::<OgImage>().await)
        .clone()
        .title("How Counting Started")
        .subtitle("A story in six minutes");
    let svg = og.to_svg();
    assert!(svg.contains("How Counting Started"));
    assert!(svg.contains("A story in six minutes"));
    assert!(svg.contains("1200"));
}

#[laravel::test(app = create)]
async fn generate_command_writes_a_png(app: Application) {
    let dir = std::env::temp_dir().join(format!(
        "rupirate-og-image-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let output = dir.join("og.png");
    app.command(&format!(
        "og-image:generate \"Test Title\" --output {}",
        output.display()
    ))
    .await
    .assert_successful()
    .assert_error_output_contains("OG image written");

    let bytes = std::fs::read(&output).unwrap();
    assert_eq!(&bytes[0..8], b"\x89PNG\r\n\x1a\n");
    let img = image::load_from_memory(&bytes).unwrap();
    assert_eq!(img.width(), 1200);
    assert_eq!(img.height(), 630);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test(app = create)]
async fn generate_command_writes_svg_without_a_font(app: Application) {
    let dir = std::env::temp_dir().join(format!(
        "rupirate-og-image-svg-test-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let output = dir.join("og.svg");
    app.command(&format!(
        "og-image:generate \"SVG Title\" --svg --output {}",
        output.display()
    ))
    .await
    .assert_successful();

    let svg = std::fs::read_to_string(&output).unwrap();
    assert!(svg.contains("SVG Title"));
    assert!(svg.starts_with("<svg"));
    std::fs::remove_dir_all(&dir).unwrap();
}
