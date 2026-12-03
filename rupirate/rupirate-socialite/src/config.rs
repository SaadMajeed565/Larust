use laravel::config::Section;

/// Configuration for the socialite package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
///
/// Provider credentials live in the framework's `social` section, not
/// here: `{PROVIDER}_CLIENT_ID`, `{PROVIDER}_CLIENT_SECRET`, and
/// `{PROVIDER}_REDIRECT_URI` (e.g. `GOOGLE_CLIENT_ID`). A provider is
/// configured only when both its client ID and secret are set.
#[derive(Clone, Section)]
pub struct SocialiteConfig {
    /// Register the package's routes (`{prefix}/{provider}` and
    /// `{prefix}/{provider}/callback`). Turn off when the app defines
    /// its own redirect/callback handlers.
    #[env("SOCIALITE_ROUTES", default = true)]
    pub routes: bool,

    /// The URL prefix of the package's routes. The framework's default
    /// callback URL is `/auth/{provider}/callback`, so the default here
    /// matches it. Change it only together with the providers'
    /// `{PROVIDER}_REDIRECT_URI` values.
    #[env("SOCIALITE_PREFIX", default = "/auth")]
    pub prefix: String,
}
