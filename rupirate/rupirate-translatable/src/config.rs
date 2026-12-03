use laravel::config::Section;

/// Configuration for the translatable package.
#[derive(Clone, Section)]
pub struct TranslatableConfig {
    /// Locale used when a translation is read without one.
    #[env("TRANSLATABLE_DEFAULT_LOCALE", default = "en")]
    pub default_locale: String,
    /// Locale tried when the requested one has no translation.
    #[env("TRANSLATABLE_FALLBACK_LOCALE", default = "en")]
    pub fallback_locale: String,
}
