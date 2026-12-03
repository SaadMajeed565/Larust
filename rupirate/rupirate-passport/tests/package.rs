use laravel::http::{Json, Request};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::Application;
use rupirate_passport::{
    authenticate_with_passport, AccessToken, Passport, PassportServiceProvider,
};
use serde_json::json;

/// A protected route: reads the token the middleware validated.
async fn me(request: Request) -> Json<serde_json::Value> {
    let token = request.extension::<AccessToken>().unwrap();
    Json(json!({ "user_id": token.user_id }))
}

/// Minimal test application: testing env, in-memory SQLite, the
/// passport provider, and one protected route.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_providers(|providers| {
            providers.add(PassportServiceProvider);
        })
        .with_routing(|routing, _| {
            // No middleware group: the `api` group would prefix this
            // with `/api`, making it `/api/api/me`.
            routing.routes(|routes| {
                routes
                    .get("/api/me", me)
                    .middleware(authenticate_with_passport);
            });
        })
        .refresh_database()
        .create()
}

/// The same app, with scopes configured.
fn create_with_scopes() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("PASSPORT_SCOPES", "read write")
        .with_providers(|providers| {
            providers.add(PassportServiceProvider);
        })
        .with_routing(|routing, _| {
            // No middleware group: the `api` group would prefix this
            // with `/api`, making it `/api/api/me`.
            routing.routes(|routes| {
                routes
                    .get("/api/me", me)
                    .middleware(authenticate_with_passport);
            });
        })
        .refresh_database()
        .create()
}

async fn make_client(app: &Application) -> (rupirate_passport::Client, String) {
    let passport = app.resolve::<Passport>().await;
    passport
        .create_client(
            "Test App",
            None,
            &["https://app.example/callback".to_string()],
            false,
        )
        .await
        .unwrap()
}

/// A session that looks like user `user_id` signed in.
fn login_session(user_id: i64) -> serde_json::Value {
    json!({ "_auth.web": { "id": user_id, "fingerprint": "test" } })
}

/// The CSRF token from an authorize page's hidden field.
fn csrf_token_from(html: &str) -> String {
    let marker = r#"name="_token" value=""#;
    let start = html.find(marker).expect("the page has a CSRF field") + marker.len();
    let end = html[start..].find('"').unwrap() + start;
    html[start..end].to_string()
}

/// The `code` (or `error`) value from a redirect location.
fn query_value(location: &str, key: &str) -> Option<String> {
    let query = location.split_once('?')?.1;
    for pair in query.split('&') {
        if let Some((name, value)) = pair.split_once('=') {
            if name == key {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// Run the authorization-code flow with PKCE (RFC 7636's example
/// verifier and challenge) and return the token pair.
async fn authorization_code_pair(
    app: &Application,
    client_id: i64,
    secret: &str,
    user_id: i64,
) -> (String, String) {
    let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
    let challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
    let authorize_url = format!(
        "/oauth/authorize?client_id={client_id}&redirect_uri=https://app.example/callback&response_type=code&state=xyz&code_challenge={challenge}&code_challenge_method=S256"
    );
    let page = app
        .get(&authorize_url)
        .with_session(login_session(user_id))
        .await;
    page.assert_ok().assert_see("Test App");
    let token = csrf_token_from(&page.text());
    let decision = app
        .post("/oauth/authorize")
        .with_cookies_from(&page)
        .header("x-csrf-token", &token)
        .form(vec![
            ("client_id", client_id.to_string()),
            ("redirect_uri", "https://app.example/callback".to_string()),
            ("state", "xyz".to_string()),
            ("decision", "allow".to_string()),
        ])
        .await;
    decision.assert_redirect();
    let location = decision.header("location").unwrap().to_string();
    let code = query_value(&location, "code").expect("a code in the redirect");
    assert_eq!(query_value(&location, "state").as_deref(), Some("xyz"));
    let exchanged = app
        .post("/oauth/token")
        .form(vec![
            ("grant_type", "authorization_code".to_string()),
            ("client_id", client_id.to_string()),
            ("client_secret", secret.to_string()),
            ("code", code),
            ("redirect_uri", "https://app.example/callback".to_string()),
            ("code_verifier", verifier.to_string()),
        ])
        .await;
    exchanged.assert_ok();
    let body = exchanged.json();
    (
        body["access_token"].as_str().unwrap().to_string(),
        body["refresh_token"].as_str().unwrap().to_string(),
    )
}

#[laravel::test(app = create)]
async fn client_credentials_grant_issues_a_token(app: Application) {
    let (client, secret) = make_client(&app).await;
    let response = app
        .post("/oauth/token")
        .form(vec![
            ("grant_type", "client_credentials".to_string()),
            ("client_id", client.id.to_string()),
            ("client_secret", secret),
        ])
        .await;
    response.assert_ok();
    let body = response.json();
    assert_eq!(body["token_type"], "Bearer");
    assert_eq!(body["expires_in"], 3600);
    assert!(body["refresh_token"].is_null());

    let access_token = body["access_token"].as_str().unwrap();
    app.get("/api/me")
        .header("authorization", format!("Bearer {access_token}"))
        .await
        .assert_ok()
        .assert_json(json!({ "user_id": null }));
}

#[laravel::test(app = create)]
async fn client_credentials_with_wrong_secret_is_unauthorized(app: Application) {
    let (client, _) = make_client(&app).await;
    app.post("/oauth/token")
        .form(vec![
            ("grant_type", "client_credentials".to_string()),
            ("client_id", client.id.to_string()),
            ("client_secret", "not-the-secret".to_string()),
        ])
        .await
        .assert_status(401)
        .assert_json(json!({
            "error": "invalid_client",
            "error_description": "invalid client: the client is unknown, revoked, or its secret doesn't match",
        }));
}

#[laravel::test(app = create)]
async fn client_credentials_with_unknown_scope_is_rejected(app: Application) {
    let (client, secret) = make_client(&app).await;
    app.post("/oauth/token")
        .form(vec![
            ("grant_type", "client_credentials".to_string()),
            ("client_id", client.id.to_string()),
            ("client_secret", secret),
            ("scope", "read".to_string()),
        ])
        .await
        .assert_status(400)
        .assert_json(json!({
            "error": "invalid_scope",
            "error_description": "invalid scope: `read` isn't a scope this server grants",
        }));
}

#[laravel::test(app = create_with_scopes)]
async fn configured_scopes_are_granted(app: Application) {
    let (client, secret) = make_client(&app).await;
    let response = app
        .post("/oauth/token")
        .form(vec![
            ("grant_type", "client_credentials".to_string()),
            ("client_id", client.id.to_string()),
            ("client_secret", secret),
            ("scope", "read".to_string()),
        ])
        .await;
    response.assert_ok();
    assert_eq!(response.json()["scope"], "read");
}

#[laravel::test(app = create)]
async fn guest_is_sent_to_login(app: Application) {
    let (client, _) = make_client(&app).await;
    app.get(format!(
        "/oauth/authorize?client_id={}&redirect_uri=https://app.example/callback&response_type=code",
        client.id
    ))
    .await
    .assert_redirect_to("/login");
}

#[laravel::test(app = create)]
async fn authorization_code_flow_with_pkce(app: Application) {
    let (client, secret) = make_client(&app).await;
    let (access_token, refresh_token) = authorization_code_pair(&app, client.id, &secret, 7).await;

    // The token acts for the user who authorized.
    app.get("/api/me")
        .header("authorization", format!("Bearer {access_token}"))
        .await
        .assert_ok()
        .assert_json(json!({ "user_id": 7 }));

    // The refresh token works, and the old access token still does
    // until it is rotated (tested below).
    assert!(!refresh_token.is_empty());
}

#[laravel::test(app = create)]
async fn authorization_denied_redirects_with_access_denied(app: Application) {
    let (client, _) = make_client(&app).await;
    let page = app
        .get(format!(
            "/oauth/authorize?client_id={}&redirect_uri=https://app.example/callback&response_type=code&state=xyz",
            client.id
        ))
        .with_session(login_session(7))
        .await;
    page.assert_ok();
    let token = csrf_token_from(&page.text());
    let decision = app
        .post("/oauth/authorize")
        .with_cookies_from(&page)
        .header("x-csrf-token", &token)
        .form(vec![
            ("client_id", client.id.to_string()),
            ("redirect_uri", "https://app.example/callback".to_string()),
            ("state", "xyz".to_string()),
            ("decision", "deny".to_string()),
        ])
        .await;
    decision.assert_redirect();
    let location = decision.header("location").unwrap().to_string();
    assert_eq!(
        query_value(&location, "error").as_deref(),
        Some("access_denied")
    );
    assert_eq!(query_value(&location, "state").as_deref(), Some("xyz"));
}

#[laravel::test(app = create)]
async fn refresh_token_grant_rotates_tokens(app: Application) {
    let (client, secret) = make_client(&app).await;
    let (access_token, refresh_token) = authorization_code_pair(&app, client.id, &secret, 7).await;

    let refreshed = app
        .post("/oauth/token")
        .form(vec![
            ("grant_type", "refresh_token".to_string()),
            ("client_id", client.id.to_string()),
            ("client_secret", secret.clone()),
            ("refresh_token", refresh_token.clone()),
        ])
        .await;
    refreshed.assert_ok();
    let body = refreshed.json();
    let new_access = body["access_token"].as_str().unwrap().to_string();
    let new_refresh = body["refresh_token"].as_str().unwrap().to_string();
    assert_ne!(new_access, access_token);
    assert_ne!(new_refresh, refresh_token);

    // The old access token no longer works.
    app.get("/api/me")
        .header("authorization", format!("Bearer {access_token}"))
        .await
        .assert_status(401);
    // The new one does.
    app.get("/api/me")
        .header("authorization", format!("Bearer {new_access}"))
        .await
        .assert_ok();

    // The old refresh token can't be replayed.
    app.post("/oauth/token")
        .form(vec![
            ("grant_type", "refresh_token".to_string()),
            ("client_id", client.id.to_string()),
            ("client_secret", secret),
            ("refresh_token", refresh_token),
        ])
        .await
        .assert_status(400)
        .assert_json(json!({
            "error": "invalid_grant",
            "error_description": "invalid grant: the refresh token was already used",
        }));
}

#[laravel::test(app = create)]
async fn revoke_and_introspect(app: Application) {
    let (client, secret) = make_client(&app).await;
    let (access_token, _) = authorization_code_pair(&app, client.id, &secret, 7).await;

    let basic = base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        format!("{}:{secret}", client.id),
    );
    let introspected = app
        .post("/oauth/introspect")
        .header("authorization", format!("Basic {basic}"))
        .form(vec![("token", access_token.clone())])
        .await;
    introspected.assert_ok();
    assert_eq!(introspected.json()["active"], true);
    assert_eq!(introspected.json()["user_id"], 7);

    // Introspection needs client authentication.
    app.post("/oauth/introspect")
        .form(vec![("token", access_token.clone())])
        .await
        .assert_status(401);

    // Revoke, then the token is dead everywhere.
    app.post("/oauth/revoke")
        .form(vec![
            ("token", access_token.clone()),
            ("client_id", client.id.to_string()),
            ("client_secret", secret),
        ])
        .await
        .assert_ok();
    let introspected = app
        .post("/oauth/introspect")
        .header("authorization", format!("Basic {basic}"))
        .form(vec![("token", access_token.clone())])
        .await;
    introspected.assert_ok();
    assert_eq!(introspected.json()["active"], false);
    app.get("/api/me")
        .header("authorization", format!("Bearer {access_token}"))
        .await
        .assert_status(401);
}

#[laravel::test(app = create)]
async fn protected_route_needs_a_token(app: Application) {
    app.get("/api/me").await.assert_status(401);
    app.get("/api/me")
        .header("authorization", "Bearer not-a-token")
        .await
        .assert_status(401);
}

#[laravel::test(app = create)]
async fn passport_client_command_creates_a_client(app: Application) {
    app.command("passport:client --name CLI --redirect https://app.example/callback")
        .await
        .assert_successful()
        .assert_output_contains("Client ID: ")
        .assert_output_contains("Client secret: ");

    let passport = app.resolve::<Passport>().await;
    let client = passport.find_client(1).await.unwrap().unwrap();
    assert_eq!(client.name, "CLI");
    assert!(client.allows_redirect_uri("https://app.example/callback"));
}

#[laravel::test(app = create)]
async fn passport_purge_command_runs(app: Application) {
    app.command("passport:purge")
        .await
        .assert_successful()
        .assert_output_contains("Purged 0 expired or revoked rows.");
}
