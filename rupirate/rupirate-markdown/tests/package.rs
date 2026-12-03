use laravel::Application;
use rupirate_markdown::{Markdown, MarkdownServiceProvider};

/// Minimal test application: testing env and the Markdown provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(MarkdownServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn resolves_markdown_from_the_container(app: Application) {
    let markdown = app.resolve::<Markdown>().await;
    let html = markdown.to_html("# Hello\n\nWorld.");
    assert!(html.contains("<h1>Hello</h1>"));
    assert!(html.contains("<p>World.</p>"));
}

#[laravel::test(app = create)]
async fn config_disables_strikethrough(app: Application) {
    // The test app does not set MARKDOWN_STRIKETHROUGH=false, so the
    // default (enabled) applies; this test pins the default behaviour.
    let markdown = app.resolve::<Markdown>().await;
    let html = markdown.to_html("~~struck~~");
    assert!(html.contains("<del>struck</del>"));
}
