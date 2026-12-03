//! Package Tools — fluent scaffolding for Laravel Rust packages.
//!
//! The Rust version of Spatie's `spatie/laravel-package-tools`:
//! describe a package with a fluent builder, then scaffold a complete,
//! working crate from it.
//!
//! ```ignore
//! use rupirate_package_tools::Package;
//!
//! Package::new("rupirate-settings")
//!     .description("Typed settings for Laravel Rust.")
//!     .has_config_file()
//!     .has_commands()
//!     .scaffold("rupirate-settings")?;
//! ```

pub mod commands;
pub mod config;
pub mod package;
pub mod package_tools;
pub mod provider;

pub use config::PackageToolsConfig;
pub use package::Package;
pub use package_tools::PackageTools;
pub use provider::PackageToolsServiceProvider;
