//! Sitemap — XML sitemaps for Laravel Rust.
//!
//! Spatie `spatie/laravel-sitemap` style: build a sitemap by hand, or
//! crawl the site and generate one.
//!
//! ```ignore
//! use rupirate_sitemap::{Changefreq, Sitemap, Url};
//!
//! let sitemap = Sitemap::new("https://example.com")
//!     .add_url("/")
//!     .add(Url::new("https://example.com/about").changefreq(Changefreq::Monthly).priority(0.8));
//! let xml = sitemap.to_xml();
//! ```

pub mod commands;
pub mod config;
pub mod crawler;
pub mod http;
pub mod provider;
pub mod sitemap;

pub use config::SitemapConfig;
pub use provider::SitemapServiceProvider;
pub use sitemap::{Changefreq, Sitemap, SitemapError, SitemapIndex, Url};
