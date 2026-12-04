use std::marker::PhantomData;

use laravel::auth::{Authenticatable, RequestGuard};
use laravel::context;
use laravel::http::Request;
use laravel::model::Model;
use serde::de::DeserializeOwned;

use crate::sanctum::{id_from_string, SANCTUM_TOKEN_ID_KEY};
use crate::Sanctum;

/// Authenticate API requests with a personal access token.
///
/// The request's `Authorization: Bearer {id}|{secret}` token is looked
/// up, its secret is checked against the stored hash, and the owning
/// user is loaded — but only when the token belongs to this guard's
/// user type (`tokenable_type` must equal the model's type name), so a
/// token minted for one user model can never authenticate as another
/// model with the same id. The token's id is stashed in the context
/// (`sanctum_token_id`) so the abilities middleware and handlers can
/// reload it.
///
/// Register the guard as a service, then use it on API routes:
///
/// ```no_run
/// # use laravel::Application;
/// # use laravel::auth::{Authenticatable, Authenticate, Authenticated, RememberToken};
/// # use laravel::hash::PasswordHash;
/// # use laravel::model::model;
/// # use laravel::time::Timestamp;
/// # use rupirate_sanctum::SanctumGuard;
/// # #[model]
/// # #[derive(Authenticatable)]
/// # pub struct User {
/// #     pub id: i64,
/// #     pub email: String,
/// #     #[serde(skip)]
/// #     pub password: PasswordHash,
/// #     #[serde(skip)]
/// #     pub remember_token: Option<RememberToken>,
/// #     pub created_at: Timestamp,
/// #     pub updated_at: Timestamp,
/// # }
/// # async fn show(user: Authenticated<User>) -> String {
/// #     user.0.email.clone()
/// # }
/// Application::configure()
///     .with_services(|services| {
///         services.singleton(|_| async move {
///             Ok(SanctumGuard::<User>::new())
///         });
///     })
///     .with_routing(|routing, _| {
///         routing.api(|route| {
///             route
///                 .middleware(Authenticate::via::<SanctumGuard<User>>())
///                 .group(|route| {
///                     route.get("/me", show);
///                 });
///         });
///     });
/// ```
///
/// The guard loads the user with the model's own `find`, so it works
/// for any model user. Users stored some other way can build their own
/// guard on [`Sanctum::find_token`].
pub struct SanctumGuard<U> {
    _user: PhantomData<fn() -> U>,
}

impl<U> SanctumGuard<U> {
    pub fn new() -> Self {
        Self { _user: PhantomData }
    }
}

impl<U> Default for SanctumGuard<U> {
    fn default() -> Self {
        Self::new()
    }
}

impl<U> RequestGuard for SanctumGuard<U>
where
    U: Model + Authenticatable<Id = U::Key>,
    U::Key: DeserializeOwned,
{
    type User = U;

    async fn user(&self, request: &Request) -> laravel::Result<Option<U>> {
        let Some(plain_text_token) = request.bearer_token() else {
            return Ok(None);
        };
        let sanctum = laravel::resolve::<Sanctum>().await?;
        let Some(token) = sanctum.find_token(plain_text_token).await? else {
            return Ok(None);
        };
        // The token belongs to exactly one user type. A token minted
        // for another model must not authenticate this one, even when
        // the two models share the id space (both tables start at 1).
        // The check runs before the token id is stashed in the context
        // and before the id is parsed, so a cross-type token also
        // cannot 500 the request through a key-type mismatch.
        if token.tokenable_type != std::any::type_name::<U>() {
            log::warn!(
                "sanctum: token {} belongs to {}, presented to a {} guard",
                token.id,
                token.tokenable_type,
                std::any::type_name::<U>()
            );
            return Ok(None);
        }
        context::add(SANCTUM_TOKEN_ID_KEY, token.id);
        let id = id_from_string::<U::Key>(&token.tokenable_id)?;
        // `find` is a generated inherent method on each model, so generic
        // code goes through the query builder — the same `__query` the
        // framework's own `model::Users` provider uses.
        laravel::model::__query::<U>().find(id).await
    }
}
