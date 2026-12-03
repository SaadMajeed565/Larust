//! OG Image — Open Graph social-share images for Laravel Rust.
//!
//! Render a 1200×630 image with a title (and optional subtitle) over a
//! solid background color or a background image, as PNG or SVG.
//! Spatie's `spatie/laravel-og-image` style API, rebuilt in Rust.
//!
//! ```ignore
//! use rupirate_og_image::OgImage;
//!
//! let png = OgImage::new()
//!     .title("How Counting Started")
//!     .subtitle("A story in six minutes")
//!     .render_png()?;
//! let svg = OgImage::new().title("Hello").to_svg()?;
//! ```

pub mod commands;
pub mod config;
pub mod og_image;
pub mod provider;

pub use config::OgImageConfig;
pub use og_image::{OgImage, OgImageError};
pub use provider::OgImageServiceProvider;
