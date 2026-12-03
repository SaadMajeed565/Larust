//! Feed — RSS, Atom, and JSON feeds.
//!
//! Build a `Feed` from items and render it as RSS 2.0, Atom 1.0, or
//! JSON Feed 1.1, in the shape of Spatie Feed. Named feeds registered
//! on the `FeedRegistry` are served at `GET /feed/{name}`.

pub mod config;
pub mod feed;
pub mod http;
pub mod provider;
pub mod registry;

pub use config::FeedConfig;
pub use feed::{Feed, FeedFormat, FeedItem};
pub use provider::FeedServiceProvider;
pub use registry::FeedRegistry;
