use laravel::config::Section;

/// Configuration for the Mailcoach SDK.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct MailcoachSdkConfig {
    /// Mailcoach API base URL, e.g. `https://my-app.mailcoach.app/api`
    /// (the `/api` suffix included).
    #[env("MAILCOACH_URL", default = "")]
    pub url: String,

    /// Mailcoach API token (create one in Mailcoach settings).
    #[env("MAILCOACH_API_TOKEN", default = "")]
    pub token: String,
}
