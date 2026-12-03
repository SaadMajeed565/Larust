//! Missing Page Redirector — redirect rules for missing pages.
//!
//! A port of Spatie's `laravel-missing-page-redirector`: when a request
//! would 404, the `redirect_missing_pages` middleware checks the
//! registered rules (exact or one-`*` wildcard) and redirects instead.

pub mod config;
pub mod middleware;
pub mod provider;
pub mod redirector;

pub use config::MissingPageRedirectorConfig;
pub use middleware::redirect_missing_pages;
pub use provider::MissingPageRedirectorServiceProvider;
pub use redirector::{Redirect, RedirectRule, Redirector};
