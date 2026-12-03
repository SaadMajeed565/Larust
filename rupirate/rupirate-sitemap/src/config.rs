use laravel::config::Section;

/// Configuration for the sitemap package.
#[derive(Clone, Section)]
pub struct SitemapConfig {
    /// Base URL the sitemap is built for (also the crawl start).
    #[env("SITEMAP_BASE_URL", default = "http://localhost")]
    pub base_url: String,
    /// Default change frequency for URLs added without one.
    #[env("SITEMAP_DEFAULT_CHANGEFREQ", default = "weekly")]
    pub default_changefreq: String,
    /// Default priority for URLs added without one.
    #[env("SITEMAP_DEFAULT_PRIORITY", default = 0.5)]
    pub default_priority: f32,
    /// Default output path for `sitemap:generate`.
    #[env("SITEMAP_PATH", default = "public/sitemap.xml")]
    pub path: String,
    /// Maximum pages the crawler visits.
    #[env("SITEMAP_CRAWL_MAX_PAGES", default = 200)]
    pub crawl_max_pages: usize,
}
