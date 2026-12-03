//! Inspire — a tiny example package for Laravel Rust.
//!
//! Registers a `Quotes` service, a `GET /inspire` route rendering a
//! namespaced view, and an `inspire:list` console command. Every rupirate
//! package follows this shape: a service provider as the entry point,
//! a config section, and `#[command]` functions discovered by the provider.

pub mod commands;
pub mod config;
pub mod provider;
pub mod quotes;

pub use config::InspireConfig;
pub use provider::InspireServiceProvider;
pub use quotes::{inspire, Quotes};
