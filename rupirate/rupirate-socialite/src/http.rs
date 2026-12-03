//! The package's routes: send the user to the provider, and receive
//! them back with their profile.

use laravel::auth::social::{self, Provider};
use laravel::container::Inject;
use laravel::http::{Json, Redirect};
use laravel::routing::Params;

use crate::socialite::{ProfileResponse, Socialite};

/// Send the user to the provider to log in.
///
/// `GET {prefix}/{provider}` — e.g. `GET /auth/google`.
pub async fn redirect(Params(provider): Params<Provider>) -> laravel::Result<Redirect> {
    social::redirect(provider)
}

/// Receive the user back from the provider and return their profile as
/// JSON.
///
/// `GET {prefix}/{provider}/callback` — e.g. `GET /auth/google/callback`.
/// The profile's tokens are left out (see [`ProfileResponse`]); apps
/// that need them should turn the package routes off and write their own
/// callback with [`Socialite::user`].
pub async fn callback(
    Params(provider): Params<Provider>,
    socialite: Inject<Socialite>,
) -> laravel::Result<Json<ProfileResponse>> {
    let user = socialite.user(provider).await?;
    Ok(Json(ProfileResponse::from(user)))
}
