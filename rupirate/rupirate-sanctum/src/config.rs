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

    /// Whether a successful authentication refreshes the token's
    /// `last_used_at`. On by default (upstream Laravel behaviour),
    /// but every authentication then performs a database write —
    /// turn it off on read-heavy APIs or on SQLite, where concurrent
    /// requests serialize on the token row's write lock.
    #[env("SANCTUM_REFRESH_LAST_USED_AT", default = true)]
    pub refresh_last_used_at: bool,
}
