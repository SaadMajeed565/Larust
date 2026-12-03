//! Settings — a typed, cached key-value store for Laravel Rust.
//!
//! The spatie/laravel-settings idea, in Rust: settings live in a database
//! table as JSON, are read through a typed API, and are cached in memory
//! so a hot setting costs no query.
//!
//! ```ignore
//! // src/app.rs
//! Application::configure().with_providers(|providers| {
//!     providers.add(rupirate_settings::SettingsServiceProvider);
//! })
//! ```
//!
//! ```ignore
//! use laravel::container::Inject;
//! use rupirate_settings::Settings;
//!
//! pub async fn show(settings: Inject<Settings>) -> String {
//!     settings.set("site.name", "Acme").await.unwrap();
//!     settings.get::<String>("site.name").await.unwrap().unwrap()
//! }
//! ```

pub mod commands;
pub mod config;
pub mod provider;
pub mod settings;
pub mod stores;

pub use config::SettingsConfig;
pub use provider::SettingsServiceProvider;
pub use settings::{Settings, SettingsError, validate_key};
pub use stores::{DatabaseStore, MemoryStore, SettingsStore};
