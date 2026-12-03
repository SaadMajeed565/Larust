use laravel::config::Section;

/// Configuration for the honeypot package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct HoneypotConfig {
    /// Whether the honeypot check runs at all.
    #[env("HONEYPOT_ENABLED", default = true)]
    pub enabled: bool,

    /// Name of the honeypot field. Humans never see it; bots fill it in.
    /// Pick something tempting, e.g. a second email field.
    #[env("HONEYPOT_FIELD", default = "extra_email")]
    pub field: String,

    /// Name of the hidden field carrying the signed form-render time.
    #[env("HONEYPOT_TIME_FIELD", default = "honeypot_time")]
    pub time_field: String,

    /// Minimum seconds between rendering the form and submitting it.
    /// Submissions faster than this are bots.
    #[env("HONEYPOT_MIN_SECONDS", default = 3)]
    pub min_seconds: u64,

    /// Maximum age of a form, in seconds (stale tokens are rejected).
    #[env("HONEYPOT_MAX_SECONDS", default = 7200)]
    pub max_seconds: u64,

    /// HMAC secret signing the time token. When empty, a random secret is
    /// generated per process — set it in production so tokens survive a
    /// restart and work across servers.
    #[env("HONEYPOT_SECRET", default = "")]
    pub secret: String,
}
