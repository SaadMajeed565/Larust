//! API-token authentication for Laravel Rust, in the spirit of
//! laravel/sanctum.
//!
//! This package is only the gap the framework leaves: Laravel Rust
//! 0.1.4 has session auth and the `RequestGuard` pattern, but no
//! personal-access-token model. So this crate adds one — tokens with
//! abilities and expiry, a bearer-token guard, and abilities middleware
//! — and nothing else. SPA cookie auth is deliberately not built: the
//! framework's session guard already covers it.
//!
//! ```no_run
//! # use laravel::Application;
//! # use laravel::auth::Authenticatable;
//! # use rupirate_sanctum::Sanctum;
//! # async fn issue<U: Authenticatable>(app: &Application, user: &U) -> laravel::Result<()> {
//! let sanctum = app.resolve::<Sanctum>().await;
//! let created = sanctum
//!     .create_token(user, "ci-deploy", &["read"], None)
//!     .await?;
//! // show created.plain_text_token once — it cannot be recovered later
//! # Ok(())
//! # }
//! ```
//!
//! Protect API routes with the guard (registered as a service by the
//! application, since it is per user type), then check abilities:
//!
//! ```no_run
//! # use laravel::Application;
//! # use laravel::auth::{Authenticatable, Authenticate, Authenticated, RememberToken};
//! # use laravel::hash::PasswordHash;
//! # use laravel::model::model;
//! # use laravel::time::Timestamp;
//! # use rupirate_sanctum::{CheckAbilities, SanctumGuard};
//! # #[model]
//! # #[derive(Authenticatable)]
//! # pub struct User {
//! #     pub id: i64,
//! #     pub email: String,
//! #     #[serde(skip)]
//! #     pub password: PasswordHash,
//! #     #[serde(skip)]
//! #     pub remember_token: Option<RememberToken>,
//! #     pub created_at: Timestamp,
//! #     pub updated_at: Timestamp,
//! # }
//! # async fn store(user: Authenticated<User>) -> String {
//! #     format!("server for {}", user.0.email)
//! # }
//! Application::configure()
//!     .with_services(|services| {
//!         services.singleton(|_| async move {
//!             Ok(SanctumGuard::<User>::new())
//!         });
//!     })
//!     .with_routing(|routing, _| {
//!         routing.api(|route| {
//!             route
//!                 .middleware(Authenticate::via::<SanctumGuard<User>>())
//!                 .middleware(CheckAbilities::new(["servers:create"]))
//!                 .group(|route| {
//!                     route.post("/servers", store);
//!                 });
//!         });
//!     });
//! ```

pub mod commands;
pub mod config;
pub mod guard;
pub mod middleware;
pub mod models;
pub mod provider;
pub mod sanctum;

pub use config::SanctumConfig;
pub use guard::SanctumGuard;
pub use middleware::{CheckAbilities, CheckAbility};
pub use models::PersonalAccessToken;
pub use provider::SanctumServiceProvider;
pub use sanctum::{NewAccessToken, Sanctum, SANCTUM_TOKEN_ID_KEY};
