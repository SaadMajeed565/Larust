//! Scout — full-text search for Laravel Rust.
//!
//! A standalone search abstraction in the shape of Laravel Scout: a model (or any
//! value) turns into a searchable array, an engine stores it, and a query builder
//! searches it. Engines: an in-memory collection engine (the default, great for
//! tests and small data), plus HTTP drivers for Meilisearch, Algolia and
//! Typesense. The package also registers an `algolia` engine for the framework's
//! own `laravel::search` — the one driver the framework doesn't ship — so a
//! searchable model can use Algolia with `SEARCH_ENGINE=algolia`.

pub mod algolia;
pub mod collection;
pub mod commands;
pub mod config;
pub mod engine;
pub mod framework;
pub(crate) mod http;
pub mod meilisearch;
pub mod provider;
pub mod scout;
pub mod searchable;
pub mod typesense;

pub use algolia::AlgoliaEngine;
pub use collection::CollectionEngine;
pub use config::ScoutConfig;
pub use engine::{Document, Engine, Filter, Hit, Operator, Query, Results, Sort};
pub use framework::{AlgoliaFrameworkEngine, AlgoliaSettings};
pub use meilisearch::MeilisearchEngine;
pub use provider::ScoutServiceProvider;
pub use scout::Scout;
pub use searchable::Searchable;
pub use typesense::TypesenseEngine;
