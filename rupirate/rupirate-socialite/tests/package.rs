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

/// A fake Google ID token: header + payload + an unverified signature.
/// The framework decodes the payload without verifying the signature,
/// so this is enough for the token-exchange path. The payload's `aud`
/// matches the dummy client id below.
const GOOGLE_ID_TOKEN: &str = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9.eyJpc3MiOiJodHRwczovL2FjY291bnRzLmdvb2dsZS5jb20iLCJhdWQiOiJ0ZXN0LWdvb2dsZS1jbGllbnQiLCJzdWIiOiIxMjM0IiwibmFtZSI6IlRheWxvciBPdHdlbGwiLCJlbWFpbCI6InRheWxvckBleGFtcGxlLmNvbSIsImVtYWlsX3ZlcmlmaWVkIjp0cnVlLCJwaWN0dXJlIjoiaHR0cHM6Ly9leGFtcGxlLmNvbS9waWMuanBnIn0.fake-signature";

/// Test application with dummy provider credentials, so the login runs
/// through the real state/PKCE/token-exchange path instead of the
/// social fake. The HTTP fake stands in for the provider's endpoints.
fn create_with_credentials() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(SocialiteServiceProvider);
        })
        .with_env("GOOGLE_CLIENT_ID", "test-google-client")
        .with_env("GOOGLE_CLIENT_SECRET", "test-google-secret")
        .with_env(
            "GOOGLE_REDIRECT_URI",
            "http://localhost/auth/google/callback",
        )
        .with_env("FACEBOOK_CLIENT_ID", "test-facebook-client")
        .with_env("FACEBOOK_CLIENT_SECRET", "test-facebook-secret")
        .with_env(
            "FACEBOOK_REDIRECT_URI",
            "http://localhost/auth/facebook/callback",
        )
        .create()
}

/// One `key=value` pair out of a query string or a form body.
fn pair_value(text: &str, key: &str) -> Option<String> {
    text.split(['?', '&']).find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            Some(v.to_string())
        } else {
            None
        }
    })
}

/// S256 of a PKCE verifier, base64url without padding, the encoding
/// the authorize URL carries as `code_challenge`.
fn s256(verifier: &str) -> String {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(verifier.as_bytes());
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in hash.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

#[test]
fn facebook_graph_api_version_is_pinned_and_current() {
    assert_eq!(
        rupirate_socialite::drivers::facebook::GRAPH_API_VERSION,
        "v26.0",
        "bump this constant (and the URLs it builds) when Meta retires the version"
    );
}

#[laravel::test(app = create_with_credentials)]
async fn google_login_completes_through_the_real_flow(app: Application) {
    let fake = laravel::http::client::fake().with(
        "oauth2.googleapis.com/token",
        serde_json::json!({
            "access_token": "google-access-token",
            "token_type": "Bearer",
            "expires_in": 3600,
            "id_token": GOOGLE_ID_TOKEN,
        }),
    );
    let redirect = app.get("/auth/google").await;
    redirect.assert_redirect();
    let location = redirect.header("location").expect("a redirect location");
    assert!(
        location.contains("accounts.google.com/o/oauth2/v2/auth"),
        "authorize url: {location}"
    );
    assert_eq!(
        pair_value(location, "code_challenge_method").as_deref(),
        Some("S256")
    );
    let state = pair_value(location, "state").expect("state in the authorize url");
    let challenge =
        pair_value(location, "code_challenge").expect("code_challenge in the authorize url");
    let callback = app
        .get(format!(
            "/auth/google/callback?state={state}&code=test-code"
        ))
        .with_cookies_from(&redirect)
        .await;
    callback.assert_ok().assert_json(serde_json::json!({
        "id": "1234",
        "name": "Taylor Otwell",
        "email": "taylor@example.com",
        "avatar": "https://example.com/pic.jpg",
    }));
    // The exchange sent the PKCE verifier the redirect created.
    let token_request = fake
        .sent()
        .into_iter()
        .find(|request| request.url().contains("oauth2.googleapis.com/token"))
        .expect("a token request");
    let body = String::from_utf8_lossy(token_request.body());
    let verifier = pair_value(&body, "code_verifier").expect("code_verifier in the token request");
    assert_eq!(s256(&verifier), challenge);
}

#[laravel::test(app = create_with_credentials)]
async fn facebook_login_completes_through_the_real_flow(app: Application) {
    let _fake = laravel::http::client::fake()
        .with(
            "graph.facebook.com/v26.0/oauth/access_token*",
            serde_json::json!({
                "access_token": "facebook-access-token",
                "token_type": "bearer",
                "expires_in": 3600,
            }),
        )
        .with(
            "graph.facebook.com/v26.0/me*",
            serde_json::json!({
                "id": "1023456789",
                "name": "Ada Lovelace",
                "email": "ada@example.com",
                "picture": {"data": {"url": "https://example.com/ada.jpg"}},
            }),
        );
    let redirect = app.get("/auth/facebook").await;
    redirect.assert_redirect();
    let location = redirect.header("location").expect("a redirect location");
    assert!(
        location.contains("www.facebook.com/v26.0/dialog/oauth"),
        "authorize url pins Graph API v26.0: {location}"
    );
    let state = pair_value(location, "state").expect("state in the authorize url");
    app.get(format!(
        "/auth/facebook/callback?state={state}&code=test-code"
    ))
    .with_cookies_from(&redirect)
    .await
    .assert_ok()
    .assert_json(serde_json::json!({
        "id": "1023456789",
        "name": "Ada Lovelace",
        "email": null,
        "avatar": "https://example.com/ada.jpg",
    }));
}

#[laravel::test(app = create_with_credentials)]
async fn facebook_profile_without_an_email_has_no_email(app: Application) {
    let _fake = laravel::http::client::fake()
        .with(
            "graph.facebook.com/v26.0/oauth/access_token*",
            serde_json::json!({
                "access_token": "facebook-access-token",
                "token_type": "bearer",
                "expires_in": 3600,
            }),
        )
        .with(
            "graph.facebook.com/v26.0/me*",
            serde_json::json!({
                "id": "1023456789",
                "name": "Ada Lovelace",
            }),
        );
    let redirect = app.get("/auth/facebook").await;
    redirect.assert_redirect();
    let location = redirect.header("location").expect("a redirect location");
    let state = pair_value(location, "state").expect("state in the authorize url");
    app.get(format!(
        "/auth/facebook/callback?state={state}&code=test-code"
    ))
    .with_cookies_from(&redirect)
    .await
    .assert_ok()
    .assert_json(serde_json::json!({
        "id": "1023456789",
        "name": "Ada Lovelace",
        "email": null,
    }));
}

#[laravel::test(app = create_with_credentials)]
async fn redirect_sets_a_login_nonce_cookie(app: Application) {
    let redirect = app.get("/auth/google").await;
    redirect.assert_redirect();
    redirect.assert_cookie_present("socialite_nonce_google");
}
