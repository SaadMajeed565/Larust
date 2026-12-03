use laravel::config::Section;

/// Configuration for the feed package (reserved for future options;
/// feeds are registered in code, not config).
#[derive(Clone, Section)]
pub struct FeedConfig {
    /// Default format served when no `?format=` is given.
    #[env("FEED_DEFAULT_FORMAT", default = "rss")]
    pub default_format: String,
}
