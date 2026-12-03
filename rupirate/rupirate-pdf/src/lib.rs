//! PDF — HTML/URL to PDF via a headless browser for Laravel Rust.
//!
//! Browsershot-style fluent API, Spatie `spatie/laravel-pdf` style:
//!
//! ```ignore
//! use rupirate_pdf::PdfRenderer;
//!
//! let pdf = renderer
//!     .html("<h1>Hello</h1>")
//!     .paper_size("A4")
//!     .landscape(false)
//!     .save("invoice.pdf")
//!     .await?;
//! ```
//!
//! Rendering shells out to a headless Chromium/Chrome binary (configurable
//! with `PDF_CHROME_PATH`). Paper size, margins, landscape, and
//! header/footer are recorded on the builder; the plain Chrome CLI cannot
//! express them, so [`Pdf::unsupported_options`] lists what a render would
//! drop — use a CDP-based renderer for those.

pub mod commands;
pub mod config;
pub mod pdf;
pub mod provider;

pub use config::PdfConfig;
pub use pdf::{Pdf, PdfError, PdfRenderer, PdfSource};
pub use provider::PdfServiceProvider;
