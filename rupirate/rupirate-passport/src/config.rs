use laravel::config::Section;

/// Configuration for the passport package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct PassportConfig {
    /// Register the package's routes under `prefix`.
    #[env("PASSPORT_ROUTES", default = true)]
    pub routes: bool,

    /// The URL prefix of the package's routes.
    #[env("PASSPORT_PREFIX", default = "/oauth")]
    pub prefix: String,

    /// Where the authorize screen sends guests to log in.
    #[env("PASSPORT_LOGIN_URL", default = "/login")]
    pub login_url: String,

    /// Access token lifetime, in minutes.
    #[env("PASSPORT_ACCESS_TOKEN_MINUTES", default = 60)]
    pub access_token_minutes: u64,

    /// Refresh token lifetime, in minutes.
    #[env("PASSPORT_REFRESH_TOKEN_MINUTES", default = 20160)]
    pub refresh_token_minutes: u64,

    /// Authorization code lifetime, in minutes.
    #[env("PASSPORT_AUTH_CODE_MINUTES", default = 10)]
    pub auth_code_minutes: u64,

    /// Personal access token lifetime, in minutes.
    #[env("PASSPORT_PERSONAL_TOKEN_MINUTES", default = 525600)]
    pub personal_token_minutes: u64,

    /// The scopes tokens may carry, comma-separated
    /// (`PASSPORT_SCOPES=read,write`). A token may only request scopes
    /// from this list; an empty list means tokens carry no scopes at all.
    #[env("PASSPORT_SCOPES", default = "")]
    pub scopes: String,
}
