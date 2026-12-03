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
//! ```ignore
//! let sanctum = app.resolve::<Sanctum>().await;
//! let created = sanctum
//!     .create_token(&user, "ci-deploy", &["read"], None)
//!     .await?;
//! // show created.plain_text_token once — it cannot be recovered later
//! ```
//!
//! Protect API routes with the guard (registered as a service by the
//! application, since it is per user type), then check abilities:
//!
//! ```ignore
//! route
//!     .middleware(Authenticate::via::<SanctumGuard<User>>())
//!     .middleware(CheckAbilities::new(["servers:create"]))
//!     .group(|route| {
//!         route.post("/servers", servers::store);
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
pub use sanctum::{NewAccessToken, SANCTUM_TOKEN_ID_KEY, Sanctum};
