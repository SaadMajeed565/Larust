use laravel::config::Section;

/// Configuration for the health package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct HealthConfig {
    /// Directory the writable-directory check verifies.
    #[env("HEALTH_DISK_PATH", default = "storage/app")]
    pub disk_path: String,

    /// Whether the provider registers the database check by default.
    #[env("HEALTH_CHECK_DATABASE", default = true)]
    pub check_database: bool,
}
