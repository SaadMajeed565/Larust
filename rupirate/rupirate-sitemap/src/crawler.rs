use std::collections::{HashSet, VecDeque};

use crate::sitemap::{Sitemap, SitemapError};

/// Result of a crawl.
#[derive(Clone, Debug)]
pub struct CrawlReport {
    /// Pages fetched.
    pub visited: usize,
    /// URLs added to the sitemap.
    pub found: usize,
}

/// Crawl the site starting at the sitemap's base URL, following same-host
/// links, and add every HTML page found to the sitemap.
///
/// Stops after `max_pages` fetches. Non-HTML responses and off-site links
/// are skipped.
pub async fn crawl(sitemap: &Sitemap, max_pages: usize) -> Result<CrawlReport, SitemapError> {
    let base = sitemap.base_url().to_string();
    let origin = origin_of(&base);
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    queue.push_back(base.clone());
    let mut found = 0usize;

    while let Some(url) = queue.pop_front() {
        if visited.len() >= max_pages {
            break;
        }
        if !visited.insert(url.clone()) {
            continue;
        }
        let response =
            laravel::http::client::get(&url)
                .await
                .map_err(|e| SitemapError::CrawlFailed {
                    url: url.clone(),
                    error: e.to_string(),
                })?;
        if !response.successful() {
            continue;
        }
        if let Some(content_type) = response.header("content-type") {
            if !content_type.contains("text/html") {
                continue;
            }
        }
        sitemap.add_url_mut(&url);
        found += 1;
        let html = response.text().into_owned();
        for link in extract_links(&html) {
            if let Some(absolute) = resolve(&origin, &url, &link) {
                if absolute.starts_with(&origin) && !visited.contains(&absolute) {
                    queue.push_back(absolute);
                }
            }
        }
    }

    Ok(CrawlReport {
        visited: visited.len(),
        found,
    })
}

/// The `scheme://host` part of a URL.
fn origin_of(url: &str) -> String {
    match url.find("://") {
        Some(pos) => {
            let rest = &url[pos + 3..];
            match rest.find('/') {
                Some(slash) => url[..pos + 3 + slash].to_string(),
                None => url.to_string(),
            }
        }
        None => url.to_string(),
    }
}

/// Resolve a link found on `current` against the site `origin`.
/// Returns `None` for fragments, non-HTTP schemes, and non-HTML targets.
pub fn resolve(origin: &str, current: &str, link: &str) -> Option<String> {
    let link = link.trim();
    if link.is_empty() || link.starts_with('#') {
        return None;
    }
    let lower = link.to_ascii_lowercase();
    if lower.starts_with("mailto:")
        || lower.starts_with("tel:")
        || lower.starts_with("javascript:")
        || lower.starts_with("data:")
    {
        return None;
    }
    // Drop the fragment.
    let link = link.split('#').next().unwrap_or("");
    if link.is_empty() {
        return None;
    }
    // Skip binary/asset targets without fetching them.
    let path_part = link.split('?').next().unwrap_or(link);
    if let Some(ext) = path_part.rsplit('.').next() {
        if matches!(
            ext.to_ascii_lowercase().as_str(),
            "jpg"
                | "jpeg"
                | "png"
                | "gif"
                | "svg"
                | "webp"
                | "ico"
                | "pdf"
                | "zip"
                | "css"
                | "js"
                | "mp4"
                | "mp3"
                | "woff"
                | "woff2"
                | "ttf"
        ) && path_part.contains('.')
        {
            return None;
        }
    }
    if link.starts_with("http://") || link.starts_with("https://") {
        return Some(link.to_string());
    }
    if let Some(rest) = link.strip_prefix("//") {
        let scheme = origin.split("://").next().unwrap_or("https");
        return Some(format!("{scheme}://{rest}"));
    }
    if let Some(path) = link.strip_prefix('/') {
        return Some(format!("{origin}/{path}"));
    }
    // Relative to the current page's directory.
    let base = match current.rfind('/') {
        Some(pos) if pos > origin.len() => &current[..pos + 1],
        _ => origin,
    };
    let base = base.trim_end_matches('/');
    Some(format!("{base}/{link}"))
}

/// Extract `href` values from HTML (case-insensitive, quoted or not).
pub fn extract_links(html: &str) -> Vec<String> {
    let bytes = html.as_bytes();
    let mut links = Vec::new();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let is_href = bytes[i..i + 4].eq_ignore_ascii_case(b"href")
            && (i == 0
                || (!bytes[i - 1].is_ascii_alphanumeric()
                    && bytes[i - 1] != b'-'
                    && bytes[i - 1] != b'_'));
        if is_href {
            let mut j = i + 4;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() {
                    if bytes[j] == b'"' || bytes[j] == b'\'' {
                        let quote = bytes[j];
                        let start = j + 1;
                        let mut end = start;
                        while end < bytes.len() && bytes[end] != quote {
                            end += 1;
                        }
                        links.push(html[start..end].to_string());
                        i = end;
                        continue;
                    }
                    let start = j;
                    let mut end = start;
                    while end < bytes.len()
                        && !bytes[end].is_ascii_whitespace()
                        && bytes[end] != b'>'
                    {
                        end += 1;
                    }
                    links.push(html[start..end].to_string());
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_quoted_and_unquoted_hrefs() {
        let html = r#"<a href="/about">About</a><a HREF='/contact'>C</a><a href=/plain>P</a><img src="/x.png">"#;
        assert_eq!(extract_links(html), vec!["/about", "/contact", "/plain"]);
    }

    #[test]
    fn resolve_handles_relative_and_absolute_links() {
        let origin = "https://example.com";
        assert_eq!(
            resolve(origin, "https://example.com/blog/post", "/about"),
            Some("https://example.com/about".to_string())
        );
        assert_eq!(
            resolve(origin, "https://example.com/blog/post", "next"),
            Some("https://example.com/blog/next".to_string())
        );
        assert_eq!(
            resolve(
                origin,
                "https://example.com/blog/post",
                "https://other.com/x"
            ),
            Some("https://other.com/x".to_string())
        );
        assert_eq!(resolve(origin, "https://example.com/", "#top"), None);
        assert_eq!(
            resolve(origin, "https://example.com/", "mailto:a@b.c"),
            None
        );
        assert_eq!(resolve(origin, "https://example.com/", "/logo.png"), None);
        assert_eq!(
            resolve(origin, "https://example.com/", "//cdn.example.com/x"),
            Some("https://cdn.example.com/x".to_string())
        );
    }
}
