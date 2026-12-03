use laravel::Application;
use laravel::testing::MakesHttpRequests;
use laravel::http::Response;
use laravel::routing::Router;
use rupirate_missing_page_redirector::{
    MissingPageRedirectorServiceProvider, redirect_missing_pages,
};

/// Minimal test application: testing env, two redirect rules, and the
/// redirector provider. `/gone` 404s on purpose; `/here` is fine.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env(
            "MISSING_PAGE_REDIRECTOR_RULES",
            r#"[{"from":"/gone","to":"/here","status":301},{"from":"/blog/*","to":"/news/*","status":302}]"#,
        )
        .with_providers(|providers| {
            providers.add(MissingPageRedirectorServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.routes(|route: &mut Router| {
                route.get("/here", || async { "you are here" });
                route
                    .get("/gone", || async { Response::new("Gone.").with_status(404u16) })
                    .middleware(redirect_missing_pages);
                route
                    .get("/blog/{slug}", || async { Response::new("Gone.").with_status(404u16) })
                    .middleware(redirect_missing_pages);
                route
                    .get("/nowhere", || async { Response::new("Gone.").with_status(404u16) })
                    .middleware(redirect_missing_pages);
            });
        })
        .create()
}

#[laravel::test(app = create)]
async fn exact_rule_redirects_301(app: Application) {
    let response = app.get("/gone").await;
    response.assert_status(301);
    assert_eq!(
        response.header("location").map(str::to_string).as_deref(),
        Some("/here")
    );
}

#[laravel::test(app = create)]
async fn wildcard_rule_redirects_302(app: Application) {
    let response = app.get("/blog/hello-world").await;
    response.assert_status(302);
    assert_eq!(
        response.header("location").map(str::to_string).as_deref(),
        Some("/news/hello-world")
    );
}

#[laravel::test(app = create)]
async fn unmatched_404_stays_404(app: Application) {
    let response = app.get("/nowhere").await;
    response.assert_not_found();
}

#[laravel::test(app = create)]
async fn non_404_passes_through(app: Application) {
    let response = app.get("/here").await;
    response.assert_ok();
    response.assert_see("you are here");
}
