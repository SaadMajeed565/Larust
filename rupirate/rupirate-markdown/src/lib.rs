//! Markdown — Markdown → HTML rendering for Laravel Rust.
//!
//! A port of Spatie's `laravel-markdown`: render Markdown with
//! GitHub-flavored extensions (tables, strikethrough, task lists),
//! configured through the `MarkdownConfig` section.

pub mod config;
pub mod markdown;
pub mod provider;

pub use config::MarkdownConfig;
pub use markdown::{Markdown, to_html};
pub use provider::MarkdownServiceProvider;
