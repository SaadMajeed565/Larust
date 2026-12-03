use laravel::auth::social::{self, Provider, User};
use laravel::testing::MakesHttpRequests;
use laravel::Application;
use rupirate_socialite::{Socialite, SocialiteServiceProvider};

/// Minimal test application: testing env + the socialite provider.
/// The social fake replaces the providers, so no credentials or
/// network are needed.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(SocialiteServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn socialite_service_resolves_with_defaults(app: Application) {
    let socialite = app.resolve::<Socialite>().await;
    assert!(socialite.routes_enabled());
    assert_eq!(socialite.prefix(), "/auth");
    assert!(Socialite::drivers().contains(&"facebook"));
    assert!(Socialite::drivers().contains(&"google"));
    assert!(Socialite::drivers().contains(&"github"));
    assert!(Socialite::drivers().contains(&"microsoft"));
}

#[laravel::test(app = create)]
async fn socialite_redirect_goes_to_the_provider(app: Application) {
    let social = social::fake().with(
        Provider::GITHUB,
        User::fake("1234")
            .name("Taylor")
            .verified_email("taylor@example.com"),
    );
    app.get("/auth/github")
        .await
        .assert_redirect_to("https://social.fake/github/authorize");
    social.assert_redirected(Provider::GITHUB);
}

#[laravel::test(app = create)]
async fn socialite_facebook_driver_is_registered(app: Application) {
    let social = social::fake().with(Provider::new("facebook"), User::fake("42").name("Sam"));
    app.get("/auth/facebook")
        .await
        .assert_redirect_to("https://social.fake/facebook/authorize");
    social.assert_redirected(Provider::new("facebook"));
}

#[laravel::test(app = create)]
async fn socialite_callback_returns_the_profile_as_json(app: Application) {
    let _social = social::fake().with(
        Provider::GITHUB,
        User::fake("1234")
            .name("Taylor")
            .verified_email("taylor@example.com"),
    );
    app.get("/auth/github/callback")
        .await
        .assert_ok()
        .assert_json(serde_json::json!({
            "provider": "github",
            "id": "1234",
            "name": "Taylor",
            "nickname": null,
            "email": "taylor@example.com",
            "avatar": null,
        }));
}

#[laravel::test(app = create)]
async fn socialite_callback_when_denied_is_forbidden(app: Application) {
    let _social = social::fake().denied(Provider::GITHUB);
    // The user cancelled the login at the provider.
    app.get("/auth/github/callback").await.assert_forbidden();
}

#[laravel::test(app = create)]
async fn socialite_unknown_provider_is_not_found(app: Application) {
    let _social = social::fake();
    app.get("/auth/nope").await.assert_not_found();
    app.get("/auth/nope/callback").await.assert_not_found();
}
