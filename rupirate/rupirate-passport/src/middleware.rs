//! Middleware: require a valid Passport bearer token, require a
//! scope on the token that already authenticated the request, and
//! require a DPoP-bound token with a valid proof (RFC 9449).

use laravel::container::Inject;
use laravel::http::{IntoResponse, Json, Next, Request, Response, StatusCode};
use serde_json::json;

use crate::models::AccessToken;
use crate::passport::Passport;

/// A 401 for a DPoP failure (RFC 9449 §7.2, RFC 6750 §3): the
/// `WWW-Authenticate` header carries the `invalid_dpop_proof` error,
/// so the client knows the token was not the problem — the proof was.
fn dpop_unauthorized(message: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "error": "invalid_dpop_proof",
            "error_description": message,
        })),
    )
        .into_response()
        .with_header(
            "www-authenticate",
            format!("DPoP error=\"invalid_dpop_proof\", error_description=\"{message}\""),
        )
}

/// A 401 from the DPoP middleware, with a `DPoP-Nonce` header
/// (RFC 9449 §4.3): the client must include the nonce in its next
/// proof. The nonce is issued best-effort — if the store fails,
/// the 401 still goes out without it.
async fn dpop_unauthorized_with_nonce(passport: &Passport, message: &str) -> Response {
    let mut response = dpop_unauthorized(message);
    if let Ok(nonce) = passport.issue_dpop_nonce().await {
        response = response.with_header("dpop-nonce", nonce);
    }
    response
}

/// A 401 for a missing or invalid bearer token (RFC 6750 §3): the
/// `WWW-Authenticate` header carries the `invalid_token` error, so
/// the client knows the token was the problem — a bare 401 leaves
/// it guessing which scheme to use.
fn bearer_unauthorized(error_description: &str) -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "error": "invalid_token",
            "error_description": error_description,
        })),
    )
        .into_response()
        .with_header(
            "www-authenticate",
            format!("Bearer error=\"invalid_token\", error_description=\"{error_description}\""),
        )
}

/// Require a valid Passport bearer token. The validated
/// [`AccessToken`] is left in the request extensions, so handlers read
/// it with `request.extension::<AccessToken>()`.
///
/// A DPoP-bound token presented as `Bearer` is rejected here
/// (RFC 9449 §7.1): a bound token is only usable with a proof, and
/// accepting it as a bearer token would silently drop the binding.
/// Such a token belongs on a route protected by
/// [`require_passport_dpop`] instead.
#[laravel::http::middleware]
pub async fn authenticate_with_passport(
    passport: Inject<Passport>,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(bearer) = request.bearer_token() else {
        return Ok(bearer_unauthorized("a bearer token is required"));
    };
    let Some(token) = passport.validate_token(bearer).await? else {
        return Ok(bearer_unauthorized(
            "the token is unknown, revoked, or expired",
        ));
    };
    if token.dpop_jkt.is_some() {
        return Ok(bearer_unauthorized(
            "the token is DPoP-bound; present it with a DPoP proof",
        ));
    }
    request.extensions_mut().insert(token);
    Ok(next.run(request).await)
}

/// Require a DPoP-bound token with a valid proof (RFC 9449 §7.1).
/// This is a standalone middleware — attach it INSTEAD of
/// [`authenticate_with_passport`], not after it, because a DPoP
/// client sends `Authorization: DPoP <token>`, not `Bearer`, and the
/// bearer middleware would reject the request before the proof is
/// ever checked.
///
/// The request must carry `Authorization: DPoP <token>` and a `DPoP`
/// header with a fresh proof for this request. The token must be
/// DPoP-bound, the proof's `ath` must be the hash of the token, and
/// the proof's key thumbprint must match the token's bound `cnf.jkt`.
/// A bearer token, a missing proof, or a proof for another key is a
/// 401 with `invalid_dpop_proof`. The validated [`AccessToken`] is
/// left in the request extensions, like
/// [`authenticate_with_passport`] does.
#[laravel::http::middleware]
pub async fn require_passport_dpop(
    passport: Inject<Passport>,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    // The token, from `Authorization: DPoP <token>`. A `Bearer`
    // token is not a DPoP presentation — it belongs on a bearer
    // route, not here.
    let Some(authorization) = request.header("authorization") else {
        return Ok(dpop_unauthorized_with_nonce(&passport, "a DPoP token is required").await);
    };
    let Some(token) = authorization
        .strip_prefix("DPoP ")
        .or_else(|| authorization.strip_prefix("dpop "))
        .map(str::trim_start)
        .filter(|token| !token.is_empty())
    else {
        return Ok(dpop_unauthorized_with_nonce(
            &passport,
            "the Authorization header must use the DPoP scheme",
        )
        .await);
    };
    let Some(access) = passport.validate_token(token).await? else {
        return Ok(dpop_unauthorized_with_nonce(
            &passport,
            "the token is unknown, revoked, or expired",
        )
        .await);
    };
    let Some(bound) = access.dpop_jkt.as_deref() else {
        return Ok(dpop_unauthorized_with_nonce(
            &passport,
            "the token is not DPoP-bound; a bearer token cannot use this route",
        )
        .await);
    };
    let bound = bound.to_owned();
    let proof = request.header("dpop").map(str::to_owned);
    // `ath` is the hash of the presented token (RFC 9449 §4.3
    // check 12), and `htu` is this request's URL without query or
    // fragment — exactly what `validate_dpop_proof` checks. The
    // proof check is shared with UserInfo (see
    // `validate_dpop_for_token`).
    let _validated = match passport
        .validate_dpop_for_token(
            token,
            &bound,
            proof.as_deref(),
            request.method().as_str(),
            &request.url(),
        )
        .await
    {
        Ok(proof) => proof,
        Err(error) => return Ok(dpop_unauthorized_with_nonce(&passport, &error.to_string()).await),
    };
    request.extensions_mut().insert(access);
    Ok(next.run(request).await)
}
/// Require the authenticated token to carry `scope`. Attach after
/// [`authenticate_with_passport`]:
///
/// ```no_run
/// use laravel::http::Request;
/// use rupirate_passport::AccessToken;
///
/// // Attach `authenticate_with_passport`, then
/// // `require_passport_scope("notes.read")`, to the route; the handler
/// // reads the validated token from the request extensions.
/// pub async fn notes(request: Request) -> laravel::Result<String> {
///     let Some(token) = request.extension::<AccessToken>() else {
///         laravel::abort!(401);
///     };
///     match token.user_id {
///         Some(user_id) => Ok(format!("user {user_id}")),
///         None => Ok("client token".to_string()),
///     }
/// }
/// ```
#[laravel::http::middleware]
pub async fn require_passport_scope(
    request: Request,
    next: Next,
    scope: String,
) -> laravel::Result<Response> {
    let Some(token) = request.extension::<AccessToken>() else {
        laravel::abort!(401);
    };
    laravel::abort_unless(token.token_can(&scope), 403)?;
    Ok(next.run(request).await)
}
