//! Media Library — attach files and image conversions to any model.
//!
//! A `MediaLibrary` service stores files under a disk root, records one
//! `media` row per file (polymorphic over the owning model, like Spatie
//! Media Library), and generates resized image conversions (thumbnails,
//! previews) with the `image` crate.

pub mod commands;
pub mod config;
pub mod library;
pub mod media;
pub mod provider;

pub use config::MediaLibraryConfig;
pub use library::MediaLibrary;
pub use media::{Conversion, Media};
pub use provider::MediaLibraryServiceProvider;
