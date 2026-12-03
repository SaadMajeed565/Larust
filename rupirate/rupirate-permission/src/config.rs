use laravel::config::Section;

/// Configuration for the permission package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct PermissionConfig {
    /// Guard name used when a role or permission is created / checked
    /// without an explicit guard.
    #[env("PERMISSION_DEFAULT_GUARD", default = "web")]
    pub default_guard: String,

    /// When `true`, `give_role` / `give_permission` /
    /// `assign_permission_to_role` create the named role/permission if it
    /// is missing. Default `false` (Spatie-like): typos fail instead of
    /// silently creating a new role.
    #[env("PERMISSION_CREATE_ON_ASSIGN", default = false)]
    pub create_on_assign: bool,
}
