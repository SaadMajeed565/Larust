use laravel::config::Section;

/// Configuration for the settings package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct SettingsConfig {
    /// The database table settings live in.
    #[env("SETTINGS_TABLE", default = "settings")]
    pub table: String,

    /// Cache all settings in memory after the first read, so hot settings
    /// cost no query. Writes on this process update the cache; other processes
    /// still need [`Settings::clear_cache`] (or disable caching) to see them.
    #[env("SETTINGS_CACHE", default = true)]
    pub cache: bool,

    /// Where settings live: `"database"` (the default, one row per key) or
    /// `"memory"` (an in-memory store — handy for tests, or for apps with
    /// no database; nothing persists across restarts).
    #[env("SETTINGS_DRIVER", default = "database")]
    pub driver: String,
}
