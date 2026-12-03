use std::time::{SystemTime, UNIX_EPOCH};

use laravel::container::Inject;
use laravel::http::Response;
use laravel::routing::Router;
use laravel::testing::MakesHttpRequests;
use laravel::Application;
use rupirate_honeypot::{validate_honeypot, Honeypot, HoneypotServiceProvider};

/// Minimal test application: testing env, the honeypot provider, and a
/// contact form protected by the middleware.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("HONEYPOT_SECRET", "test-secret")
        .with_env("HONEYPOT_MIN_SECONDS", "0")
        .with_providers(|providers| {
            providers.add(HoneypotServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route: &mut Router| {
                route.get("/contact", show_form);
                route.post("/contact", submit).middleware(validate_honeypot);
            });
        })
        .create()
}

async fn show_form(honeypot: Inject<Honeypot>) -> Response {
    Response::new(honeypot.render()).with_header("content-type", "text/html")
}

async fn submit() -> &'static str {
    "submitted"
}

#[laravel::test(app = create)]
async fn form_renders_honeypot_fields(app: Application) {
    app.get("/contact")
        .await
        .assert_ok()
        .assert_see("extra_email")
        .assert_see("honeypot_time");
}

#[laravel::test(app = create)]
async fn human_submission_passes(app: Application) {
    let honeypot = app.resolve::<Honeypot>().await;
    // Render the token now (min_seconds is 0 in this test app, so a
    // fresh token is a valid human submission).
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let token = honeypot.time_token(now);
    let response = app
        .post("/contact")
        .form([("honeypot_time", token.as_str()), ("extra_email", "")])
        .await;
    response.assert_ok();
}

#[laravel::test(app = create)]
async fn bot_submission_is_rejected(app: Application) {
    let honeypot = app.resolve::<Honeypot>().await;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let token = honeypot.time_token(now);
    // Filled honeypot field.
    let response = app
        .post("/contact")
        .form([
            ("honeypot_time", token.as_str()),
            ("extra_email", "bot@example.com"),
        ])
        .await;
    response.assert_status(422);

    // Missing time token.
    let response = app.post("/contact").form([("extra_email", "")]).await;
    response.assert_status(422);
}
