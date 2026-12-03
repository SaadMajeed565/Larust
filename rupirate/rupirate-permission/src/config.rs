use laravel::config::Section;

/// Configuration for the permission package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct PermissionConfig {
    /// Guard name used when a role or permission is created without one.
    #[env("PERMISSION_DEFAULT_GUARD", default = "web")]
    pub default_guard: String,
}
