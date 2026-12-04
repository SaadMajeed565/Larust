use laravel::http::{Middleware, Next, Request, Response};
use laravel::session::StartSession;

use crate::Sanctum;

/// Start a session for first-party (SPA) requests, and pass every
/// other request through untouched.
///
/// Upstream Laravel's `EnsureFrontendRequestsAreStateful`: when the
/// request comes from a stateful domain (`Sanctum::from_frontend`,
/// i.e. its `Referer` or `Origin` matches `SANCTUM_STATEFUL_DOMAINS`),
/// the session is started, so the guard can authenticate the
/// request from the session cookie. When it does not, the request
/// passes through unchanged — no session, no cookies, no CSRF — so
/// a third-party API client is never given a session it did not ask
/// for.
///
/// Attach it **before** the guard on API routes, and attach
/// `EncryptCookies` **before** it:
///
/// ```no_run
/// # use laravel::Application;
/// # use laravel::auth::{Authenticatable, Authenticate, Authenticated, RememberToken};
/// # use laravel::cookie::EncryptCookies;
/// # use laravel::hash::PasswordHash;
/// # use laravel::model::model;
/// # use laravel::time::Timestamp;
/// # use rupirate_sanctum::{EnsureFrontendRequestsAreStateful, SanctumGuard};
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
///                 .middleware(EncryptCookies::default())
///                 .middleware(EnsureFrontendRequestsAreStateful)
///                 .middleware(Authenticate::via::<SanctumGuard<User>>())
///                 .group(|route| {
///                     route.get("/me", show);
///                 });
///         });
///     });
/// ```
///
/// `EncryptCookies` is required because the session cookie is
/// encrypted (the web group's `EncryptCookies` encrypts it when the
/// user logs in), and the session cannot be read from an encrypted
/// cookie. Without it, first-party requests silently get a fresh
/// empty session and a `401`. The web group already includes
/// `EncryptCookies` (and `StartSession`), so API routes in the web
/// group do not need this middleware for the session — but the
/// guard's first-party check still applies there, so a third-party
/// request never gets session auth.
///
/// The session is started by delegating to the framework's
/// `StartSession` middleware, so it behaves exactly like the web
/// group's session. One caveat, from the framework: the `cookie`
/// session driver requires the `EncryptCookies` middleware to be
/// present, or the request fails with a 500. The default driver is
/// `file`, so this works out of the box; when the application uses
/// the `cookie` driver, `EncryptCookies` before this middleware
/// covers that too.
pub struct EnsureFrontendRequestsAreStateful;

impl Middleware for EnsureFrontendRequestsAreStateful {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let sanctum = laravel::resolve::<Sanctum>().await?;
        if !sanctum.from_frontend(&request) {
            return Ok(next.run(request).await);
        }
        StartSession.handle(request, next).await
    }
}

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
