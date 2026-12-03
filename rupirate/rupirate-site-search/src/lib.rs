//! Site Search — index content and search it.
//!
//! Spatie `spatie/laravel-site-search` style: an in-memory inverted index
//! over documents (pages, models, anything implementing [`Searchable`]).
//!
//! ```ignore
//! use rupirate_site_search::{Document, SiteSearch};
//!
//! let search = SiteSearch::new();
//! search.index(Document::new("post-1", "Hello World", "The body…", "/posts/1"));
//! let results = search.search("hello");
//! ```

pub mod commands;
pub mod config;
pub mod http;
pub mod provider;
pub mod search;

pub use config::SiteSearchConfig;
pub use provider::SiteSearchServiceProvider;
pub use search::{Document, SearchResult, Searchable, SiteSearch};
