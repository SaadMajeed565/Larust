use laravel::config::Section;

/// Configuration for the analytics package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
///
/// `access_token` is a Google Analytics Data API OAuth access token
/// (from a service account or user OAuth flow); the package sends it as
/// a bearer token. `property_id` is the GA4 property, e.g. `123456789`.
#[derive(Clone, Section)]
pub struct AnalyticsConfig {
    #[env("ANALYTICS_PROPERTY_ID", default = "")]
    pub property_id: String,

    #[env("ANALYTICS_ACCESS_TOKEN", default = "")]
    pub access_token: String,

    #[env(
        "ANALYTICS_BASE_URL",
        default = "https://analyticsdata.googleapis.com/v1beta"
    )]
    pub base_url: String,
}
