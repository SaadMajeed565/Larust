//! The HTTP layer: the authorization page, the token endpoint, token
//! revocation, and token introspection (RFC 6749, RFC 7009, RFC 7662).

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Redirect, Request, Response, StatusCode};
use laravel::session::Session;
use laravel::validation::Valid;
use laravel::view::{data, view};
use serde_json::json;

use crate::passport::{split_scopes, Passport, PassportError};

/// What the session guard stores for a signed-in user: their ID, as
/// whatever the app's user model uses for IDs.
#[derive(serde::Deserialize)]
struct AuthSession {
    id: serde_json::Value,
}

/// The signed-in user's ID, when the session guard has one.
///
/// The guard stores the logged-in user under `_auth.web` as
/// `{ id, fingerprint }`. Test requests seed it with
/// `.with_session(json!({ "_auth.web": { "id": 1, "fingerprint": "test" } }))`.
fn current_user_id(session: &Session) -> Option<i64> {
    let stored = session.get::<AuthSession>("_auth.web")?;
    match stored.id {
        serde_json::Value::Number(number) => number.as_i64(),
        serde_json::Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

/// Percent-encode a value for a query string.
fn url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Append `params` to a URL's query string.
fn append_query(url: &str, params: &[(&str, &str)]) -> String {
    let separator = if url.contains('?') { '&' } else { '?' };
    let query = params
        .iter()
        .map(|(key, value)| format!("{}={}", url_encode(key), url_encode(value)))
        .collect::<Vec<_>>()
        .join("&");
    format!("{url}{separator}{query}")
}

/// An OAuth error as JSON, with the right status (RFC 6749 §5.2).
fn oauth_error(error: &PassportError) -> Response {
    let (status, code) = error.oauth_error();
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
    (
        status,
        Json(json!({
            "error": code,
            "error_description": error.to_string(),
        })),
    )
        .into_response()
}

fn oauth_error_code(status: u16, code: &str, description: &str) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
    (
        status,
        Json(json!({
            "error": code,
            "error_description": description,
        })),
    )
        .into_response()
}

/// The authorization request's query string.
#[laravel::query]
pub struct AuthorizeQuery {
    /// The client asking for access.
    pub client_id: Option<i64>,
    /// Where to send the user back.
    pub redirect_uri: Option<String>,
    /// Must be `code`.
    pub response_type: Option<String>,
    /// The scopes the client is asking for, space-delimited.
    pub scope: Option<String>,
    /// Opaque value the client wants echoed back.
    pub state: Option<String>,
    /// The PKCE challenge.
    pub code_challenge: Option<String>,
    /// The PKCE challenge method (`S256` or `plain`).
    pub code_challenge_method: Option<String>,
}

/// Show the authorization page, or send the user to sign in first.
///
/// Guests are redirected to `login_url`. A bad client, redirect URI,
/// or response type is sent back to the client with an OAuth error,
/// when there is a safe redirect URI to use.
pub async fn authorize_get(
    session: Session,
    passport: Inject<Passport>,
    laravel::http::Query(query): laravel::http::Query<AuthorizeQuery>,
) -> laravel::Result<Response> {
    if current_user_id(&session).is_none() {
        return Ok(Redirect::to(passport.login_url()).into_response());
    }
    let Some(client_id) = query.client_id else {
        laravel::abort!(400, "client_id is required");
    };
    let client = match passport.find_client(client_id).await? {
        Some(client) if !client.revoked => client,
        _ => laravel::abort!(400, "unknown or revoked client"),
    };
    let Some(redirect_uri) = query.redirect_uri.as_deref() else {
        laravel::abort!(400, "redirect_uri is required");
    };
    if !client.allows_redirect_uri(redirect_uri) {
        laravel::abort!(400, "redirect_uri is not registered for this client");
    }
    if query.response_type.as_deref() != Some("code") {
        let url = append_query(redirect_uri, &[("error", "unsupported_response_type")]);
        return Ok(Redirect::to(&url).into_response());
    }
    let scopes = query.scope.as_deref().map(split_scopes).unwrap_or_default();
    if let Err(_error) = passport.validate_scopes(&scopes) {
        let url = append_query(redirect_uri, &[("error", "invalid_scope")]);
        return Ok(Redirect::to(&url).into_response());
    }
    let client_name = client.name;
    let client_id = client.id;
    let redirect_uri = redirect_uri.to_owned();
    let state = query.state.unwrap_or_default();
    let code_challenge = query.code_challenge.unwrap_or_default();
    let code_challenge_method = query.code_challenge_method.unwrap_or_default();
    let action_url = format!("{}/authorize", passport.prefix());
    Ok(view(
        "passport::authorize",
        data! {
            client_name,
            client_id,
            scopes,
            redirect_uri,
            state,
            code_challenge,
            code_challenge_method,
            action_url,
        },
    )
    .into_response())
}

/// The authorization form: what the user decided, and the request it
/// answers.
#[laravel::input]
#[validate(anyone)]
pub struct AuthorizeForm {
    /// The client asking for access.
    pub client_id: i64,
    /// Where to send the user back.
    pub redirect_uri: Option<String>,
    /// The scopes the client asked for, space-delimited.
    pub scope: Option<String>,
    /// Opaque value the client wants echoed back.
    pub state: Option<String>,
    /// The PKCE challenge.
    pub code_challenge: Option<String>,
    /// The PKCE challenge method.
    pub code_challenge_method: Option<String>,
    /// `allow` or `deny`.
    pub decision: String,
}

/// Handle the authorization decision: issue a code and send the user
/// back, or send them back with `access_denied`.
pub async fn authorize_post(
    session: Session,
    passport: Inject<Passport>,
    Valid(form): Valid<AuthorizeForm>,
) -> laravel::Result<Response> {
    let Some(user_id) = current_user_id(&session) else {
        return Ok(Redirect::to(passport.login_url()).into_response());
    };
    let client = match passport.find_client(form.client_id).await? {
        Some(client) if !client.revoked => client,
        _ => laravel::abort!(400, "unknown or revoked client"),
    };
    let Some(redirect_uri) = form.redirect_uri.as_deref() else {
        laravel::abort!(400, "redirect_uri is required");
    };
    if !client.allows_redirect_uri(redirect_uri) {
        laravel::abort!(400, "redirect_uri is not registered for this client");
    }
    let mut params: Vec<(&str, &str)> = Vec::new();
    if let Some(state) = form.state.as_deref() {
        if !state.is_empty() {
            params.push(("state", state));
        }
    }
    if form.decision != "allow" {
        let mut denied = vec![("error", "access_denied")];
        denied.extend(params.iter().copied());
        let url = append_query(redirect_uri, &denied);
        return Ok(Redirect::to(&url).into_response());
    }
    let scopes = form.scope.as_deref().map(split_scopes).unwrap_or_default();
    if passport.validate_scopes(&scopes).is_err() {
        let mut invalid = vec![("error", "invalid_scope")];
        invalid.extend(params.iter().copied());
        let url = append_query(redirect_uri, &invalid);
        return Ok(Redirect::to(&url).into_response());
    }
    let code = passport
        .create_auth_code(
            user_id,
            client.id,
            &scopes,
            Some(redirect_uri.to_owned()),
            form.code_challenge
                .filter(|challenge| !challenge.is_empty()),
            form.code_challenge_method
                .filter(|method| !method.is_empty()),
        )
        .await?;
    let mut granted = vec![("code", code.as_str())];
    granted.extend(params.iter().copied());
    let url = append_query(redirect_uri, &granted);
    Ok(Redirect::to(&url).into_response())
}

/// The token endpoint's form body.
#[laravel::input]
#[validate(anyone)]
pub struct TokenForm {
    /// `authorization_code`, `refresh_token`, or `client_credentials`.
    pub grant_type: Option<String>,
    /// The client ID (or HTTP Basic auth).
    pub client_id: Option<String>,
    /// The client secret (or HTTP Basic auth).
    pub client_secret: Option<String>,
    /// The authorization code, for the authorization-code grant.
    pub code: Option<String>,
    /// Must match the authorization request's redirect URI.
    pub redirect_uri: Option<String>,
    /// The PKCE verifier.
    pub code_verifier: Option<String>,
    /// The refresh token, for the refresh-token grant.
    pub refresh_token: Option<String>,
    /// The scopes being asked for, space-delimited.
    pub scope: Option<String>,
}

/// The client credentials from HTTP Basic auth, or the form body.
fn client_credentials(
    request: &Request,
    client_id: Option<&str>,
    client_secret: Option<&str>,
) -> Option<(i64, Option<String>)> {
    if let Some(authorization) = request.header("authorization") {
        if let Some(encoded) = authorization.strip_prefix("Basic ") {
            if let Ok(decoded) = STANDARD.decode(encoded) {
                if let Ok(text) = String::from_utf8(decoded) {
                    if let Some((id, secret)) = text.split_once(':') {
                        if let Ok(id) = id.parse::<i64>() {
                            return Some((id, Some(secret.to_owned())));
                        }
                    }
                }
            }
        }
    }
    let id = client_id?.parse::<i64>().ok()?;
    Some((id, client_secret.map(str::to_owned)))
}

/// The token endpoint: authorization-code (with PKCE), refresh-token,
/// and client-credentials grants.
pub async fn token(passport: Inject<Passport>, request: Request) -> laravel::Result<Response> {
    let form = match request.parse::<TokenForm>() {
        Ok(form) => form,
        Err(_) => {
            return Ok(oauth_error_code(
                400,
                "invalid_request",
                "the request body couldn't be parsed",
            ));
        }
    };
    let Some((client_id, client_secret)) = client_credentials(
        &request,
        form.client_id.as_deref(),
        form.client_secret.as_deref(),
    ) else {
        return Ok(oauth_error_code(
            400,
            "invalid_request",
            "client_id is required",
        ));
    };
    let client = match passport
        .authenticate_client(client_id, client_secret.as_deref())
        .await
    {
        Ok(client) => client,
        Err(error) => return Ok(oauth_error(&error)),
    };
    let scopes = form.scope.as_deref().map(split_scopes).unwrap_or_default();
    let result = match form.grant_type.as_deref() {
        Some("authorization_code") => {
            let Some(code) = form.code.as_deref() else {
                return Ok(oauth_error_code(400, "invalid_request", "code is required"));
            };
            passport
                .exchange_code(
                    code,
                    &client,
                    form.redirect_uri.as_deref(),
                    form.code_verifier.as_deref(),
                )
                .await
        }
        Some("refresh_token") => {
            let Some(refresh_token) = form.refresh_token.as_deref() else {
                return Ok(oauth_error_code(
                    400,
                    "invalid_request",
                    "refresh_token is required",
                ));
            };
            passport.refresh(refresh_token, &client).await
        }
        Some("client_credentials") => passport.client_credentials(&client, &scopes).await,
        Some(other) => {
            return Ok(oauth_error(&PassportError::UnsupportedGrantType(
                other.to_owned(),
            )));
        }
        None => {
            return Ok(oauth_error_code(
                400,
                "invalid_request",
                "grant_type is required",
            ));
        }
    };
    match result {
        Ok(pair) => Ok((StatusCode::OK, Json(pair)).into_response()),
        Err(error) => Ok(oauth_error(&error)),
    }
}

/// The revocation form body.
#[laravel::input]
#[validate(anyone)]
pub struct RevokeForm {
    /// The token to revoke.
    pub token: Option<String>,
    /// `access_token` or `refresh_token` — a hint, not a requirement.
    pub token_type_hint: Option<String>,
    /// The client ID (or HTTP Basic auth).
    pub client_id: Option<String>,
    /// The client secret (or HTTP Basic auth).
    pub client_secret: Option<String>,
}

/// Revoke a token (RFC 7009). Always answers 200, even for a token
/// that was never issued — a token's absence must not leak whether it
/// existed.
pub async fn revoke(passport: Inject<Passport>, request: Request) -> laravel::Result<Response> {
    let form = request.parse::<RevokeForm>().unwrap_or(RevokeForm {
        token: None,
        token_type_hint: None,
        client_id: None,
        client_secret: None,
    });
    if let Some((client_id, client_secret)) = client_credentials(
        &request,
        form.client_id.as_deref(),
        form.client_secret.as_deref(),
    ) {
        if passport
            .authenticate_client(client_id, client_secret.as_deref())
            .await
            .is_err()
        {
            return Ok(oauth_error_code(
                401,
                "invalid_client",
                "the client credentials don't match",
            ));
        }
    }
    if let Some(token) = form.token.as_deref() {
        match form.token_type_hint.as_deref() {
            Some("refresh_token") => {
                let _ = passport.revoke_refresh_token(token).await;
            }
            _ => {
                if !passport.revoke_token(token).await.unwrap_or(false) {
                    let _ = passport.revoke_refresh_token(token).await;
                }
            }
        }
    }
    Ok((StatusCode::OK, Json(json!({}))).into_response())
}

/// The introspection form body.
#[laravel::input]
#[validate(anyone)]
pub struct IntrospectForm {
    /// The token to introspect.
    pub token: Option<String>,
    /// The client ID (or HTTP Basic auth).
    pub client_id: Option<String>,
    /// The client secret (or HTTP Basic auth).
    pub client_secret: Option<String>,
}

/// Introspect a token (RFC 7662). Client authentication is required:
/// only the client a token was issued to may ask about it.
pub async fn introspect(passport: Inject<Passport>, request: Request) -> laravel::Result<Response> {
    let form = match request.parse::<IntrospectForm>() {
        Ok(form) => form,
        Err(_) => {
            return Ok(oauth_error_code(
                400,
                "invalid_request",
                "the request body couldn't be parsed",
            ));
        }
    };
    let Some((client_id, client_secret)) = client_credentials(
        &request,
        form.client_id.as_deref(),
        form.client_secret.as_deref(),
    ) else {
        return Ok(oauth_error_code(
            401,
            "invalid_client",
            "client authentication is required",
        ));
    };
    let client = match passport
        .authenticate_client(client_id, client_secret.as_deref())
        .await
    {
        Ok(client) => client,
        Err(error) => return Ok(oauth_error(&error)),
    };
    let Some(token) = form.token.as_deref() else {
        return Ok(oauth_error_code(
            400,
            "invalid_request",
            "token is required",
        ));
    };
    let mut introspection = match passport.introspect(token).await {
        Ok(introspection) => introspection,
        Err(error) => return Ok(oauth_error(&PassportError::Storage(error.to_string()))),
    };
    // A token only answers to its own client.
    if introspection.active && introspection.client_id != Some(client.id) {
        introspection = crate::passport::Introspection {
            active: false,
            client_id: None,
            user_id: None,
            scope: None,
            exp: None,
            token_type: None,
        };
    }
    Ok((StatusCode::OK, Json(introspection)).into_response())
}
