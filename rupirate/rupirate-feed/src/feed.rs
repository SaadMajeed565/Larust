//! Feed building and rendering: RSS 2.0, Atom 1.0, and JSON Feed 1.1.

use chrono::{DateTime, Utc};
use serde_json::json;

/// One feed item.
#[derive(Debug, Clone)]
pub struct FeedItem {
    pub id: String,
    pub title: String,
    pub link: String,
    pub summary: Option<String>,
    pub content: Option<String>,
    pub author: Option<String>,
    pub updated: DateTime<Utc>,
    pub published: Option<DateTime<Utc>>,
}

impl FeedItem {
    pub fn new(id: impl Into<String>, title: impl Into<String>, link: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            link: link.into(),
            summary: None,
            content: None,
            author: None,
            updated: Utc::now(),
            published: None,
        }
    }

    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    pub fn content(mut self, content: impl Into<String>) -> Self {
        self.content = Some(content.into());
        self
    }

    pub fn author(mut self, author: impl Into<String>) -> Self {
        self.author = Some(author.into());
        self
    }

    pub fn updated(mut self, updated: DateTime<Utc>) -> Self {
        self.updated = updated;
        self
    }

    pub fn published(mut self, published: DateTime<Utc>) -> Self {
        self.published = Some(published);
        self
    }
}

/// A feed: metadata plus items, renderable as RSS, Atom, or JSON Feed.
#[derive(Debug, Clone, Default)]
pub struct Feed {
    pub title: String,
    pub description: String,
    pub link: String,
    pub items: Vec<FeedItem>,
}

impl Feed {
    pub fn new(
        title: impl Into<String>,
        description: impl Into<String>,
        link: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            link: link.into(),
            items: Vec::new(),
        }
    }

    pub fn item(mut self, item: FeedItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = FeedItem>) -> Self {
        self.items.extend(items);
        self
    }

    /// The feed's latest update, or now when it has no items.
    pub fn updated(&self) -> DateTime<Utc> {
        self.items
            .iter()
            .map(|i| i.updated)
            .max()
            .unwrap_or_else(Utc::now)
    }

    /// Render as RSS 2.0.
    pub fn to_rss(&self) -> String {
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\">\n<channel>\n",
        );
        out.push_str(&format!(
            "<title>{}</title>\n<link>{}</link>\n<description>{}</description>\n",
            escape(&self.title),
            escape(&self.link),
            escape(&self.description)
        ));
        for item in &self.items {
            out.push_str("<item>\n");
            out.push_str(&format!("<title>{}</title>\n", escape(&item.title)));
            out.push_str(&format!("<link>{}</link>\n", escape(&item.link)));
            out.push_str(&format!("<guid>{}</guid>\n", escape(&item.id)));
            if let Some(summary) = &item.summary {
                out.push_str(&format!("<description>{}</description>\n", escape(summary)));
            }
            if let Some(author) = &item.author {
                out.push_str(&format!("<author>{}</author>\n", escape(author)));
            }
            out.push_str(&format!(
                "<pubDate>{}</pubDate>\n",
                item.published
                    .unwrap_or(item.updated)
                    .format("%a, %d %b %Y %H:%M:%S GMT")
            ));
            out.push_str("</item>\n");
        }
        out.push_str("</channel>\n</rss>\n");
        out
    }

    /// Render as Atom 1.0.
    pub fn to_atom(&self) -> String {
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\">\n",
        );
        out.push_str(&format!("<title>{}</title>\n", escape(&self.title)));
        out.push_str(&format!(
            "<subtitle>{}</subtitle>\n",
            escape(&self.description)
        ));
        out.push_str(&format!("<link href=\"{}\"/>\n", escape(&self.link)));
        out.push_str(&format!("<id>{}</id>\n", escape(&self.link)));
        out.push_str(&format!(
            "<updated>{}</updated>\n",
            self.updated().to_rfc3339()
        ));
        for item in &self.items {
            out.push_str("<entry>\n");
            out.push_str(&format!("<title>{}</title>\n", escape(&item.title)));
            out.push_str(&format!("<link href=\"{}\"/>\n", escape(&item.link)));
            out.push_str(&format!("<id>{}</id>\n", escape(&item.id)));
            out.push_str(&format!(
                "<updated>{}</updated>\n",
                item.updated.to_rfc3339()
            ));
            if let Some(published) = item.published {
                out.push_str(&format!(
                    "<published>{}</published>\n",
                    published.to_rfc3339()
                ));
            }
            if let Some(summary) = &item.summary {
                out.push_str(&format!("<summary>{}</summary>\n", escape(summary)));
            }
            if let Some(content) = &item.content {
                out.push_str(&format!(
                    "<content type=\"html\">{}</content>\n",
                    escape(content)
                ));
            }
            if let Some(author) = &item.author {
                out.push_str(&format!(
                    "<author><name>{}</name></author>\n",
                    escape(author)
                ));
            }
            out.push_str("</entry>\n");
        }
        out.push_str("</feed>\n");
        out
    }

    /// Render as JSON Feed 1.1.
    pub fn to_json(&self) -> String {
        let items: Vec<_> = self
            .items
            .iter()
            .map(|item| {
                let mut object = json!({
                    "id": item.id,
                    "title": item.title,
                    "url": item.link,
                    "date_modified": item.updated.to_rfc3339(),
                });
                if let Some(summary) = &item.summary {
                    object["summary"] = json!(summary);
                }
                if let Some(content) = &item.content {
                    object["content_html"] = json!(content);
                }
                if let Some(published) = item.published {
                    object["date_published"] = json!(published.to_rfc3339());
                }
                if let Some(author) = &item.author {
                    object["author"] = json!({ "name": author });
                }
                object
            })
            .collect();
        serde_json::to_string_pretty(&json!({
            "version": "https://jsonfeed.org/version/1.1",
            "title": self.title,
            "description": self.description,
            "home_page_url": self.link,
            "feed_url": self.link,
            "items": items,
        }))
        .unwrap_or_default()
    }

    /// Render in the requested format, with its media type.
    pub fn render(&self, format: FeedFormat) -> (String, &'static str) {
        match format {
            FeedFormat::Rss => (self.to_rss(), "application/rss+xml"),
            FeedFormat::Atom => (self.to_atom(), "application/atom+xml"),
            FeedFormat::Json => (self.to_json(), "application/feed+json"),
        }
    }
}

/// A feed output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedFormat {
    Rss,
    Atom,
    Json,
}

impl FeedFormat {
    /// Parse `rss` / `atom` / `json` (case-insensitive); anything else is
    /// RSS, the default.
    pub fn from_name(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "atom" => FeedFormat::Atom,
            "json" => FeedFormat::Json,
            _ => FeedFormat::Rss,
        }
    }
}

/// Escape text for XML element content and attribute values.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn sample() -> Feed {
        let at = Utc.with_ymd_and_hms(2026, 12, 2, 11, 5, 38).unwrap();
        Feed::new("My Blog", "Posts & news", "https://example.com").item(
            FeedItem::new("1", "Hello <World>", "https://example.com/hello")
                .summary("First & best")
                .content("<p>Hello</p>")
                .author("Taylor")
                .updated(at)
                .published(at),
        )
    }

    #[test]
    fn rss_escapes_and_dates() {
        let rss = sample().to_rss();
        assert!(rss.contains("<title>My Blog</title>"));
        assert!(rss.contains("<description>Posts &amp; news</description>"));
        assert!(rss.contains("<title>Hello &lt;World&gt;</title>"));
        assert!(rss.contains("<description>First &amp; best</description>"));
        assert!(rss.contains("<pubDate>Wed, 02 Dec 2026 11:05:38 GMT</pubDate>"));
        assert!(rss.contains("<guid>1</guid>"));
    }

    #[test]
    fn atom_renders_entries() {
        let atom = sample().to_atom();
        assert!(atom.contains("<feed xmlns=\"http://www.w3.org/2005/Atom\">"));
        assert!(atom.contains("<updated>2026-12-02T11:05:38+00:00</updated>"));
        assert!(atom.contains("<content type=\"html\">&lt;p&gt;Hello&lt;/p&gt;</content>"));
        assert!(atom.contains("<author><name>Taylor</name></author>"));
    }

    #[test]
    fn json_feed_parses_back() {
        let parsed: serde_json::Value = serde_json::from_str(&sample().to_json()).unwrap();
        assert_eq!(parsed["version"], "https://jsonfeed.org/version/1.1");
        assert_eq!(parsed["items"][0]["title"], "Hello <World>");
        assert_eq!(parsed["items"][0]["content_html"], "<p>Hello</p>");
        assert_eq!(parsed["items"][0]["author"]["name"], "Taylor");
    }

    #[test]
    fn format_names() {
        assert_eq!(FeedFormat::from_name("atom"), FeedFormat::Atom);
        assert_eq!(FeedFormat::from_name("JSON"), FeedFormat::Json);
        assert_eq!(FeedFormat::from_name("rss"), FeedFormat::Rss);
        assert_eq!(FeedFormat::from_name("other"), FeedFormat::Rss);
    }
}
