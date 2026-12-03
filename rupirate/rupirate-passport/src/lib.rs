//! Passport — a full OAuth2 server for Laravel Rust.
//!
//! The laravel/passport idea, in Rust: clients, authorization codes
//! (with PKCE), client credentials, refresh tokens, personal access
//! tokens, scopes, revocation, and introspection.
//!
//! ```ignore
//! // src/app.rs
//! Application::configure().with_providers(|providers| {
//!     providers.add(rupirate_passport::PassportServiceProvider);
//! })
//! ```
//!
//! Then run `migrate` once — the package ships migrations for the
//! `oauth_clients`, `oauth_access_tokens`, `oauth_refresh_tokens`, and
//! `oauth_auth_codes` tables — and create a client:
//!
//! ```bash
//! laravel passport:client --name="My App" --redirect=https://example.com/callback
//! ```
//!
//! The routes, all under `/oauth` by default:
//!
//! | Route | What it does |
//! |---|---|
//! | `GET /oauth/authorize` | The consent screen (logged-in users) |
//! | `POST /oauth/authorize` | Approve or deny the authorization |
//! | `POST /oauth/token` | Exchange a code, refresh a token, or client credentials |
//! | `POST /oauth/revoke` | Revoke a token (RFC 7009) |
//! | `POST /oauth/introspect` | Token introspection (RFC 7662) |
//!
//! Protect an API route with the middleware, and read the token in the
//! handler:
//!
//! ```ignore
//! use laravel::http::Request;
//! use rupirate_passport::{AccessToken, authenticate_with_passport};
//!
//! route.get("/api/me", me).middleware(authenticate_with_passport);
//!
//! pub async fn me(request: Request) -> String {
//!     let token = request.extension::<AccessToken>().unwrap();
//!     format!("user {}", token.user_id.unwrap_or(0))
//! }
//! ```

pub mod commands;
pub mod config;
pub mod http;
pub mod middleware;
pub mod models;
pub mod passport;
pub mod provider;

pub use config::PassportConfig;
pub use middleware::{authenticate_with_passport, require_passport_scope};
pub use models::{AccessToken, Client, TokenPair};
pub use passport::{Introspection, Passport, PassportError};
pub use provider::PassportServiceProvider;
