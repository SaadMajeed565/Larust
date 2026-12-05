//! Socialite, OAuth login for Laravel Rust, in the Socialite style.
//!
//! The laravel/socialite idea, in Rust: send users to a provider to log
//! in, and get their verified profile back. Built on the framework's own
//! social login (`laravel::auth::social`), which already ships Google,
//! GitHub, and Microsoft drivers, this package adds the Socialite-style
//! API, a Facebook driver, and ready-made routes.
//!
//! ```no_run
//! # use laravel::Application;
//! // src/app.rs
//! Application::configure().with_providers(|providers| {
//!     providers.add(rupirate_socialite::SocialiteServiceProvider);
//! });
//! ```
//!
//! Set a provider's credentials in the environment, e.g.
//! `GOOGLE_CLIENT_ID`, `GOOGLE_CLIENT_SECRET`, `GOOGLE_REDIRECT_URI`,
//! then send users to `/auth/google`. The callback at
//! `/auth/google/callback` returns the profile as JSON by default.
//! For a real app, turn the package routes off (`SOCIALITE_ROUTES=false`)
//! and write your own callback that finds or creates the user:
//!
//! ```no_run
//! use laravel::auth::social::Provider;
//! use laravel::http::Redirect;
//! use laravel::routing::Params;
//! use rupirate_socialite::Socialite;
//!
//! pub async fn callback(
//!     Params(provider): Params<Provider>,
//!     socialite: laravel::container::Inject<Socialite>,
//! ) -> laravel::Result<Redirect> {
//!     let profile = socialite.user(provider).await?;
//!     // Find or create the user by `profile.provider` + `profile.id`,
//!     // then log them in.
//!     Ok(Redirect::to("/dashboard"))
//! }
//! ```

pub mod config;
pub mod drivers;
pub mod http;
pub mod provider;
pub mod socialite;

pub use config::SocialiteConfig;
pub use provider::SocialiteServiceProvider;
pub use socialite::{ProfileResponse, Socialite};

/// The framework's social login types, re-exported for convenience.
pub use laravel::auth::social::{
    Driver, Error as SocialError, Provider, Token, User as SocialUser,
};
