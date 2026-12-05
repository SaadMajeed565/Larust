//! The package's routes: send the user to the provider, and receive
//! them back with their profile.
//!
//! The login is bound to the browser that started it twice: the
//! framework's state (kept in the session, checked single-use) and a
//! per-login nonce (kept in the session, carried in a cookie, checked
//! here before the profile is fetched). The state alone stops the
//! straightforward login-CSRF attack; the nonce adds a second,
//! browser-bound check, so the protection does not rest entirely on
//! the session store. A callback whose cookie is missing or does not
//! match the session's nonce is a 403, and the state is left
//! unconsumed, so the same browser can retry.

use laravel::auth::social::{self, Provider};
use laravel::container::Inject;
use laravel::cookie::{Cookie, Removal};
use laravel::http::{Json, Request, Response};
use laravel::routing::Params;
use laravel::session::Session;
use subtle::ConstantTimeEq;

use crate::socialite::{ProfileResponse, Socialite};

/// The session key holding the login nonce for a provider, and the
/// cookie that carries it back. One slot per provider, like the
/// framework's own `social.{provider}` state slot: a second login
/// with the same provider overwrites the first.
fn nonce_session_key(provider: &str) -> String {
    format!("socialite.{provider}.nonce")
}

fn nonce_cookie_name(provider: &str) -> String {
    let safe: String = provider
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("socialite_nonce_{safe}")
}

/// Whether the nonce the browser sent matches the one this session
/// stored when the login started, in constant time. `None` when the
/// session holds no nonce, a login started before this check, or a
/// test running against the social fake, whose requests do not share
/// a session, in which case there is nothing to bind, and the
/// framework's state check is the only gate. A missing cookie when
/// the session holds a nonce is a mismatch, not a skip: the browser
/// that started the login always carries the cookie.
fn nonce_matches(session: &Session, request: &Request, provider: &str) -> Option<bool> {
    let expected = session.get::<String>(&nonce_session_key(provider))?;
    let presented = request
        .cookie(&nonce_cookie_name(provider))
        .unwrap_or_default();
    Some(bool::from(presented.as_bytes().ct_eq(expected.as_bytes())))
}

/// Send the user to the provider to log in.
///
/// `GET {prefix}/{provider}`, e.g. `GET /auth/google`.
///
/// Besides the framework's redirect (which stores the state and PKCE
/// verifier in the session), this stores a per-login nonce in the
/// session and sets it as a cookie, so the callback can check that
/// the browser finishing the login is the browser that started it.
pub async fn redirect(
    Params(provider): Params<Provider>,
    session: Session,
) -> laravel::Result<Response> {
    let redirect = social::redirect(provider.clone())?;
    log::info!("socialite: login started with {}", provider.as_str());
    let nonce = laravel::str::random(40);
    session.put(&nonce_session_key(provider.as_str()), &nonce);
    Ok(Response::new(redirect)
        .with_cookie(Cookie::new(nonce_cookie_name(provider.as_str()), nonce)))
}

/// Receive the user back from the provider and return their profile as
/// JSON.
///
/// `GET {prefix}/{provider}/callback`, e.g. `GET /auth/google/callback`.
/// The profile's tokens are left out (see [`ProfileResponse`]); apps
/// that need them should turn the package routes off and write their own
/// callback with [`Socialite::user`].
///
/// The nonce is checked before the profile is fetched: when this
/// session stored a nonce for the provider, the request must carry
/// the matching nonce cookie, or the callback is a 403 and the login
/// is left unconsumed. A provider error becomes a generic 502, the
/// provider's `error_description` is logged, never reflected, because
/// it can echo request parameters.
pub async fn callback(
    Params(provider): Params<Provider>,
    session: Session,
    socialite: Inject<Socialite>,
    request: Request,
) -> laravel::Result<Response> {
    if let Some(matches) = nonce_matches(&session, &request, provider.as_str()) {
        if matches {
            session.forget(&nonce_session_key(provider.as_str()));
        } else {
            log::warn!(
                "socialite: callback for {} rejected: the login nonce does not match",
                provider.as_str()
            );
            return Err(social::Error::InvalidState.into());
        }
    }
    let name = nonce_cookie_name(provider.as_str());
    match socialite.user(provider.clone()).await {
        Ok(user) => {
            log::info!(
                "socialite: login completed with {} (id {})",
                provider.as_str(),
                user.id
            );
            Ok(Response::new(Json(ProfileResponse::from(user))).with_cookie(Removal::from(name)))
        }
        Err(error) => {
            match &error {
                social::Error::Denied => {
                    log::info!(
                        "socialite: login with {} denied by the user",
                        provider.as_str()
                    );
                }
                social::Error::InvalidState => {
                    log::warn!(
                        "socialite: callback for {} rejected: invalid state",
                        provider.as_str()
                    );
                }
                social::Error::Provider(_) => {
                    // The description can echo request parameters, so
                    // log the fact, not the text, and answer generic.
                    log::warn!(
                        "socialite: provider {} returned an error on the callback",
                        provider.as_str()
                    );
                    return Err(laravel::abort_with(502, "the provider returned an error"));
                }
                _ => {
                    log::warn!(
                        "socialite: callback for {} failed: {error}",
                        provider.as_str()
                    );
                }
            }
            Err(error.into())
        }
    }
}
