use laravel::config::Section;

/// Configuration for the missing-page redirector.
///
/// Rules are a JSON array of `{"from": "...", "to": "...", "status": 301}`
/// objects. `from` matches exactly, or with one `*` wildcard whose
/// capture is substituted into `to` (also at its `*`).
#[derive(Clone, Section)]
pub struct MissingPageRedirectorConfig {
    /// JSON array of redirect rules.
    #[env("MISSING_PAGE_REDIRECTOR_RULES", default = "[]")]
    pub rules: String,
}
