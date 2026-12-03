use std::marker::PhantomData;

use laravel::auth::{Authenticatable, RequestGuard};
use laravel::context;
use laravel::http::Request;
use laravel::model::Model;
use serde::de::DeserializeOwned;

use crate::Sanctum;
use crate::sanctum::{SANCTUM_TOKEN_ID_KEY, id_from_string};

/// Authenticate API requests with a personal access token.
///
/// The request's `Authorization: Bearer {id}|{secret}` token is looked
/// up, its secret is checked against the stored hash, and the owning
/// user is loaded. The token's id is stashed in the context
/// (`sanctum_token_id`) so the abilities middleware and handlers can
/// reload it.
///
/// Register the guard as a service, then use it on API routes:
///
/// ```ignore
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
///                     route.get("/me", me::show);
///                 });
///         });
///     })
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
        context::add(SANCTUM_TOKEN_ID_KEY, token.id);
        let id = id_from_string::<U::Key>(&token.tokenable_id)?;
        // `find` is a generated inherent method on each model, so generic
        // code goes through the query builder — the same `__query` the
        // framework's own `model::Users` provider uses.
        Ok(laravel::model::__query::<U>().find(id).await?)
    }
}
