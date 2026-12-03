use laravel::config::Section;

/// Configuration for the backup package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct BackupConfig {
    /// Comma-separated paths (relative to the app base, or absolute) to
    /// include in the backup.
    #[env("BACKUP_SOURCES", default = "storage/app")]
    pub sources: String,

    /// Directory backup archives are written to.
    #[env("BACKUP_DESTINATION", default = "storage/app/backups")]
    pub destination: String,

    /// Backups older than this many days are removed by `backup:clean`.
    #[env("BACKUP_KEEP_DAYS", default = 30)]
    pub keep_days: u32,

    /// Include a database dump in the backup (SQLite: a copy of the
    /// database file; other drivers: not yet supported, skipped).
    #[env("BACKUP_INCLUDE_DATABASE", default = true)]
    pub include_database: bool,

    /// Database URL, used to locate the SQLite file for the dump.
    #[env("DATABASE_URL", default = "")]
    pub database_url: String,
}
