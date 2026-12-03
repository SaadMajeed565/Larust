//! Response Cache — full-page response caching for Laravel Rust.
//!
//! Spatie `spatie/laravel-responsecache` style: GET/HEAD responses are
//! stored in the application cache and served on repeat requests.
//!
//! ```ignore
//! // src/app.rs
//! use rupirate_response_cache::cache_response;
//!
//! Application::configure()
//!     .with_middleware(|middleware, _| {
//!         middleware.web(|web| {
//!             web.append(cache_response);
//!         });
//!     })
//! ```

pub mod commands;
pub mod config;
pub mod middleware;
pub mod provider;
pub mod response_cache;

pub use config::ResponseCacheConfig;
pub use middleware::cache_response;
pub use provider::ResponseCacheServiceProvider;
pub use response_cache::{CachedResponse, ResponseCache};
