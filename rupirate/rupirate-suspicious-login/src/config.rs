use laravel::config::Section;

/// Configuration for the suspicious-login package.
#[derive(Clone, Section)]
pub struct SuspiciousLoginConfig {
    /// Dispatch a `SuspiciousLoginDetected` event on suspicious logins.
    #[env("SUSPICIOUS_LOGIN_NOTIFY", default = true)]
    pub notify_on_suspicious: bool,
    /// Maximum known logins remembered per user (oldest are dropped).
    #[env("SUSPICIOUS_LOGIN_MAX_KNOWN", default = 10)]
    pub max_known_per_user: usize,
}
