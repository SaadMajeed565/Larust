use laravel::config::Section;

/// Configuration for the activity log.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct ActivityLogConfig {
    /// Default log name when an entry doesn't name one.
    #[env("ACTIVITYLOG_DEFAULT_LOG", default = "default")]
    pub default_log: String,

    /// Entries older than this many days are removed by `activitylog:clean`.
    #[env("ACTIVITYLOG_RETENTION_DAYS", default = 365)]
    pub retention_days: u32,
}
