//! Middleware: require a valid Passport bearer token, and require a
//! scope on the token that already authenticated the request.

use laravel::container::Inject;
use laravel::http::{Next, Request, Response};

use crate::models::AccessToken;
use crate::passport::Passport;

/// Require a valid Passport bearer token. The validated
/// [`AccessToken`] is left in the request extensions, so handlers read
/// it with `request.extension::<AccessToken>()`.
///
/// ```ignore
/// use rupirate_passport::middleware::authenticate_with_passport;
///
/// route.get("/api/me", me).middleware(authenticate_with_passport);
/// ```
#[laravel::http::middleware]
pub async fn authenticate_with_passport(
    passport: Inject<Passport>,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let Some(bearer) = request.bearer_token() else {
        laravel::abort!(401);
    };
    let Some(token) = passport.validate_token(bearer).await? else {
        laravel::abort!(401);
    };
    request.extensions_mut().insert(token);
    Ok(next.run(request).await)
}

/// Require the authenticated token to carry `scope`. Attach after
/// [`authenticate_with_passport`]:
///
/// ```ignore
/// use rupirate_passport::middleware::{authenticate_with_passport, require_passport_scope};
///
/// route
///     .get("/api/notes", notes)
///     .middleware(authenticate_with_passport)
///     .middleware(require_passport_scope("notes.read".to_string()));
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
