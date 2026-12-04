//! Events Sanctum dispatches, so applications can react to
//! authentication without wrapping the guard.

use laravel::event::Event;

use crate::models::PersonalAccessToken;

/// Fired when a bearer token authenticates a request, after the
/// token passed Sanctum's checks. Upstream Laravel's
/// `TokenAuthenticated` event. The token row carries only the
/// stored hash, never the plaintext, so it is safe to log or pass
/// to a listener. Not fired for session-authenticated (SPA)
/// requests or for `acting_as` — those are not token
/// authentications. An event with no listeners dispatches
/// successfully, so applications that do not listen for it pay
/// nothing. A listener that fails does not fail the request: the
/// guard logs the failure and continues.
///
/// ```no_run
/// use laravel::event::Event;
/// use rupirate_sanctum::TokenAuthenticated;
///
/// async fn on_token_authenticated(event: Event<TokenAuthenticated>) {
///     // e.g. record the token's last-seen IP, or alert on a new device.
///     let _ = event.token.id;
/// }
/// ```
#[derive(Clone, Debug, Event)]
pub struct TokenAuthenticated {
    /// The token that authenticated the request.
    pub token: PersonalAccessToken,
}
