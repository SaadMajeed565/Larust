use laravel::config::Section;

/// Configuration for the sanctum package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Debug, Section)]
pub struct SanctumConfig {
    /// How long new tokens live, in minutes. `0` means tokens never
    /// expire unless an explicit expiry is passed to `create_token`.
    #[env("SANCTUM_EXPIRATION", default = 0)]
    pub expiration_minutes: u64,
}
