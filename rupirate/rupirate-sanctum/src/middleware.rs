use laravel::http::{Middleware, Next, Request, Response};

use crate::Sanctum;

/// Let through only requests whose token grants every listed ability.
///
/// Use it after `Authenticate::via::<SanctumGuard<User>>()` — the guard
/// stashes the token id in the context, and this middleware reloads the
/// token from it. The order is required: placed before the guard, the
/// context is empty and every request gets a `403`, even with a valid
/// token. A request with no token, or a token missing an ability, gets
/// a `403`. An empty ability list denies everything — if a route needs
/// no ability check, do not attach this middleware at all.
///
/// ```no_run
/// # use laravel::Application;
/// # use laravel::auth::{Authenticatable, Authenticate, Authenticated, RememberToken};
/// # use laravel::hash::PasswordHash;
/// # use laravel::model::model;
/// # use laravel::time::Timestamp;
/// # use rupirate_sanctum::{CheckAbilities, SanctumGuard};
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
/// # async fn store(user: Authenticated<User>) -> String {
/// #     format!("server for {}", user.0.email)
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
///                 .middleware(CheckAbilities::new(["servers:create", "servers:delete"]))
///                 .group(|route| {
///                     route.post("/servers", store);
///                 });
///         });
///     });
/// ```
pub struct CheckAbilities {
    abilities: Vec<String>,
}

impl CheckAbilities {
    pub fn new(abilities: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            abilities: abilities.into_iter().map(Into::into).collect(),
        }
    }
}

impl Middleware for CheckAbilities {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let sanctum = laravel::resolve::<Sanctum>().await?;
        let allowed = match sanctum.current_token().await? {
            Some(token) => token.can_all(&self.abilities),
            None => false,
        };
        if !allowed {
            return Err(laravel::abort(403));
        }
        Ok(next.run(request).await)
    }
}

/// Let through only requests whose token grants at least one listed
/// ability. See [`CheckAbilities`] for the all-abilities version.
pub struct CheckAbility {
    abilities: Vec<String>,
}

impl CheckAbility {
    pub fn new(abilities: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            abilities: abilities.into_iter().map(Into::into).collect(),
        }
    }
}

impl Middleware for CheckAbility {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let sanctum = laravel::resolve::<Sanctum>().await?;
        let allowed = match sanctum.current_token().await? {
            Some(token) => token.can_any(&self.abilities),
            None => false,
        };
        if !allowed {
            return Err(laravel::abort(403));
        }
        Ok(next.run(request).await)
    }
}
