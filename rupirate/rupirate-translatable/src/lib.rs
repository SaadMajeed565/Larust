//! Translatable — model fields in several locales, stored as JSON.
//!
//! Spatie `spatie/laravel-translatable` style: each translatable field
//! holds `{"en": "Hello", "fr": "Bonjour"}` in a JSON column, and
//! reading a field falls back through the fallback locale to the first
//! available translation.
//!
//! ```ignore
//! use rupirate_translatable::{HasTranslations, TranslatableFields, Translations};
//!
//! let mut product = Product {
//!     translations: TranslatableFields::new(),
//!     ..Default::default()
//! };
//! product.set_translation("name", "en", "Red ball");
//! product.set_translation("name", "fr", "Ballon rouge");
//! assert_eq!(product.get_translation("name", "fr", "en"), Some("Ballon rouge"));
//! assert_eq!(product.get_translation("name", "de", "en"), Some("Red ball")); // fallback
//! ```

pub mod commands;
pub mod config;
pub mod provider;
pub mod translatable;

pub use config::TranslatableConfig;
pub use provider::TranslatableServiceProvider;
pub use translatable::{
    HasTranslations, TranslatableFields, TranslatableService, Translations,
};
