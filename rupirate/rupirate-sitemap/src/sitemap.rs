use std::fmt;
use std::path::Path;
use std::sync::{Arc, RwLock};

use crate::config::SitemapConfig;

/// Errors sitemap building/crawling can return.
#[derive(Debug, thiserror::Error)]
pub enum SitemapError {
    #[error("invalid URL {0:?}: a sitemap URL must not be empty")]
    InvalidUrl(String),
    #[error("crawl failed for {url}: {error}")]
    CrawlFailed { url: String, error: String },
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// How often a URL is likely to change (`<changefreq>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changefreq {
    Always,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
    Never,
}

impl Changefreq {
    /// Parse `daily`, `weekly`, … (case-insensitive).
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_lowercase().as_str() {
            "always" => Self::Always,
            "hourly" => Self::Hourly,
            "daily" => Self::Daily,
            "weekly" => Self::Weekly,
            "monthly" => Self::Monthly,
            "yearly" => Self::Yearly,
            "never" => Self::Never,
            _ => return None,
        })
    }
}

impl fmt::Display for Changefreq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Always => "always",
            Self::Hourly => "hourly",
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
            Self::Never => "never",
        })
    }
}

/// One URL in a sitemap (`<url>`).
#[derive(Clone, Debug)]
pub struct Url {
    /// Absolute URL.
    pub loc: String,
    /// Last modification date (`YYYY-MM-DD`).
    pub lastmod: Option<String>,
    /// How often the page changes.
    pub changefreq: Option<Changefreq>,
    /// Priority relative to other URLs (0.0–1.0).
    pub priority: Option<f32>,
}

impl Url {
    /// A URL with no optional fields set.
    pub fn new(loc: impl Into<String>) -> Self {
        Self {
            loc: loc.into(),
            lastmod: None,
            changefreq: None,
            priority: None,
        }
    }

    /// Last modification date (`YYYY-MM-DD`).
    pub fn lastmod(mut self, date: impl Into<String>) -> Self {
        self.lastmod = Some(date.into());
        self
    }

    /// How often the page changes.
    pub fn changefreq(mut self, changefreq: Changefreq) -> Self {
        self.changefreq = Some(changefreq);
        self
    }

    /// Priority relative to other URLs; clamped to 0.0–1.0.
    pub fn priority(mut self, priority: f32) -> Self {
        self.priority = Some(priority.clamp(0.0, 1.0));
        self
    }
}

/// A sitemap (`<urlset>`): a list of URLs for one site.
///
/// Cloneable and cheap to share: clones point at the same URL list.
#[derive(Clone, Debug)]
pub struct Sitemap {
    base_url: String,
    urls: Arc<RwLock<Vec<Url>>>,
    default_changefreq: Option<Changefreq>,
    default_priority: Option<f32>,
    path: String,
    crawl_max_pages: usize,
}

impl Sitemap {
    /// A sitemap for `base_url` (trailing `/` stripped).
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            urls: Arc::new(RwLock::new(Vec::new())),
            default_changefreq: None,
            default_priority: None,
            path: "public/sitemap.xml".to_string(),
            crawl_max_pages: 200,
        }
    }

    /// Build from the package config section.
    pub fn from_config(config: &SitemapConfig) -> Self {
        Self {
            base_url: config.base_url.trim_end_matches('/').to_string(),
            urls: Arc::new(RwLock::new(Vec::new())),
            default_changefreq: Changefreq::parse(&config.default_changefreq),
            default_priority: Some(config.default_priority.clamp(0.0, 1.0)),
            path: config.path.clone(),
            crawl_max_pages: config.crawl_max_pages.max(1),
        }
    }

    /// The base URL this sitemap is built for.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Default output path for `save` / `sitemap:generate`.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Maximum pages the crawler visits.
    pub fn crawl_max_pages(&self) -> usize {
        self.crawl_max_pages
    }

    /// Default changefreq applied to URLs added without one.
    pub fn default_changefreq(mut self, changefreq: Changefreq) -> Self {
        self.default_changefreq = Some(changefreq);
        self
    }

    /// Default priority applied to URLs added without one.
    pub fn default_priority(mut self, priority: f32) -> Self {
        self.default_priority = Some(priority.clamp(0.0, 1.0));
        self
    }

    /// Add a URL. Returns `self` for chaining; duplicates (same `loc`)
    /// are ignored. This is a builder-style `add`, not `std::ops::Add`:
    /// callers use `sitemap.add(url)` without importing the trait, so
    /// implementing the trait instead would break them.
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, url: Url) -> Self {
        self.add_mut(url);
        self
    }

    /// Add a URL without chaining. Takes `&self`: the sitemap is a
    /// shared service, so the URL list is behind a lock.
    pub fn add_mut(&self, url: Url) {
        let mut url = url;
        if url.changefreq.is_none() {
            url.changefreq = self.default_changefreq;
        }
        if url.priority.is_none() {
            url.priority = self.default_priority;
        }
        let mut urls = self.urls.write().unwrap_or_else(|e| e.into_inner());
        if !urls.iter().any(|u| u.loc == url.loc) {
            urls.push(url);
        }
    }

    /// Add a path relative to the base URL, e.g. `add_url("/about")`.
    pub fn add_url(self, path: impl AsRef<str>) -> Self {
        self.add_url_mut(path);
        self
    }

    /// Add a path relative to the base URL, without chaining.
    pub fn add_url_mut(&self, path: impl AsRef<str>) {
        let path = path.as_ref();
        let loc = if path.starts_with("http://") || path.starts_with("https://") {
            path.to_string()
        } else {
            format!("{}{}", self.base_url, ensure_leading_slash(path))
        };
        self.add_mut(Url::new(loc));
    }

    /// Add many URLs at once.
    pub fn add_all(self, urls: impl IntoIterator<Item = Url>) -> Self {
        for url in urls {
            self.add_mut(url);
        }
        self
    }

    /// All URLs, in insertion order.
    pub fn urls(&self) -> Vec<Url> {
        self.urls.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Number of URLs.
    pub fn len(&self) -> usize {
        self.urls.read().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// `true` when the sitemap holds no URLs.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Render the sitemap as XML.
    pub fn to_xml(&self) -> String {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
        for url in self.urls() {
            out.push_str("  <url>\n");
            out.push_str(&format!("    <loc>{}</loc>\n", escape_xml(&url.loc)));
            if let Some(lastmod) = &url.lastmod {
                out.push_str(&format!("    <lastmod>{}</lastmod>\n", escape_xml(lastmod)));
            }
            if let Some(changefreq) = &url.changefreq {
                out.push_str(&format!("    <changefreq>{changefreq}</changefreq>\n"));
            }
            if let Some(priority) = &url.priority {
                out.push_str(&format!("    <priority>{priority:.1}</priority>\n"));
            }
            out.push_str("  </url>\n");
        }
        out.push_str("</urlset>\n");
        out
    }

    /// Render and write the sitemap to `path` (defaults to the configured
    /// path). Returns the path written.
    pub fn save(&self, path: Option<&str>) -> Result<std::path::PathBuf, SitemapError> {
        let path = path
            .map(str::to_string)
            .unwrap_or_else(|| self.path.clone());
        let path = Path::new(&path).to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(&path, self.to_xml())?;
        Ok(path)
    }
}

fn ensure_leading_slash(path: &str) -> String {
    if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    }
}

/// Escape text for embedding in XML.
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// A sitemap index (`<sitemapindex>`): a list of sitemaps, for sites
/// with more than one sitemap file (or more than 50,000 URLs).
#[derive(Clone, Debug, Default)]
pub struct SitemapIndex {
    entries: Vec<(String, Option<String>)>,
}

impl SitemapIndex {
    /// An empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a sitemap location, with an optional last-mod date.
    pub fn add(mut self, loc: impl Into<String>, lastmod: Option<String>) -> Self {
        self.entries.push((loc.into(), lastmod));
        self
    }

    /// Render the index as XML.
    pub fn to_xml(&self) -> String {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str(
            "<sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
        );
        for (loc, lastmod) in &self.entries {
            out.push_str("  <sitemap>\n");
            out.push_str(&format!("    <loc>{}</loc>\n", escape_xml(loc)));
            if let Some(lastmod) = lastmod {
                out.push_str(&format!("    <lastmod>{}</lastmod>\n", escape_xml(lastmod)));
            }
            out.push_str("  </sitemap>\n");
        }
        out.push_str("</sitemapindex>\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_a_urlset() {
        let sitemap = Sitemap::new("https://example.com")
            .add_url("/")
            .add(
                Url::new("https://example.com/about")
                    .lastmod("2026-12-01")
                    .changefreq(Changefreq::Monthly)
                    .priority(0.8),
            );
        let xml = sitemap.to_xml();
        assert!(xml.contains("<loc>https://example.com/</loc>"));
        assert!(xml.contains("<lastmod>2026-12-01</lastmod>"));
        assert!(xml.contains("<changefreq>monthly</changefreq>"));
        assert!(xml.contains("<priority>0.8</priority>"));
        assert!(xml.contains("<urlset"));
    }

    #[test]
    fn escapes_ampersands_in_urls() {
        let sitemap =
            Sitemap::new("https://example.com").add_url("/search?q=a&lang=en");
        assert!(sitemap
            .to_xml()
            .contains("<loc>https://example.com/search?q=a&amp;lang=en</loc>"));
    }

    #[test]
    fn priority_is_clamped() {
        let url = Url::new("https://example.com").priority(2.5);
        assert_eq!(url.priority, Some(1.0));
        let url = Url::new("https://example.com").priority(-1.0);
        assert_eq!(url.priority, Some(0.0));
    }

    #[test]
    fn duplicate_urls_are_ignored() {
        let sitemap = Sitemap::new("https://example.com")
            .add_url("/about")
            .add_url("/about");
        assert_eq!(sitemap.len(), 1);
    }

    #[test]
    fn changefreq_parses() {
        assert_eq!(Changefreq::parse("daily"), Some(Changefreq::Daily));
        assert_eq!(Changefreq::parse("WEEKLY"), Some(Changefreq::Weekly));
        assert_eq!(Changefreq::parse("nope"), None);
    }

    #[test]
    fn renders_a_sitemap_index() {
        let xml = SitemapIndex::new()
            .add("https://example.com/sitemap-posts.xml", Some("2026-12-01".into()))
            .add("https://example.com/sitemap-pages.xml", None)
            .to_xml();
        assert!(xml.contains("<sitemapindex"));
        assert!(xml.contains("<loc>https://example.com/sitemap-posts.xml</loc>"));
        assert!(xml.contains("<lastmod>2026-12-01</lastmod>"));
    }
}
