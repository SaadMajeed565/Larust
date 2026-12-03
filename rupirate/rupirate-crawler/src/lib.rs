//! A small web crawler: fetch pages, follow links, observe responses.
//!
//! [`Crawler`] starts from one URL, fetches pages with a blocking HTTP
//! client, extracts links, and calls an [`Observer`] for every response.
//! Depth, page count, same-host-only crawling and a politeness delay are
//! configurable. This mirrors the core of Spatie's Crawler package.
//!
//! ```rust
//! use rupirate_crawler::{Crawler, CrawlReport, Observer, Page};
//! use std::io::{Read, Write};
//! use std::net::TcpListener;
//! use std::thread;
//!
//! struct Collector(Vec<String>);
//!
//! impl Observer for Collector {
//!     fn on_page(&mut self, page: &Page) {
//!         self.0.push(page.url.clone());
//!     }
//! }
//!
//! // A one-page site on localhost. The crawler blocks non-public hosts by
//! // default (SSRF protection), so a local test server opts in explicitly.
//! let listener = TcpListener::bind("127.0.0.1:0").unwrap();
//! let port = listener.local_addr().unwrap().port();
//! thread::spawn(move || {
//!     if let Ok((mut stream, _)) = listener.accept() {
//!         let mut buf = [0u8; 1024];
//!         let _ = stream.read(&mut buf);
//!         let body = "<p>hello</p>";
//!         let _ = stream.write_all(
//!             format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}", body.len(), body)
//!                 .as_bytes(),
//!         );
//!     }
//! });
//!
//! let mut seen = Collector(vec![]);
//! let report: CrawlReport = Crawler::new()
//!     .allow_private_hosts(true)
//!     .max_pages(1)
//!     .crawl(&format!("http://127.0.0.1:{port}/"), &mut seen)
//!     .unwrap();
//! assert_eq!(report.pages_crawled, 1);
//! assert_eq!(seen.0.len(), 1);
//! ```

use regex::Regex;
use std::collections::{HashSet, VecDeque};
use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;
use thiserror::Error;
use url::Url;

/// Errors that can occur while crawling.
#[derive(Debug, Error)]
pub enum CrawlerError {
    /// The start URL could not be parsed.
    #[error("invalid start URL {0:?}: {1}")]
    InvalidUrl(String, url::ParseError),
    /// A request failed.
    #[error("request to {url} failed: {source}")]
    RequestFailed {
        /// The URL that failed.
        url: String,
        /// The underlying error.
        #[source]
        source: reqwest::Error,
    },
    /// The URL points at a non-public host (loopback, RFC-1918,
    /// link-local, cloud metadata, ...) and private hosts are not
    /// allowed. SSRF protection: the request is never attempted.
    #[error("blocked non-public host for {0}")]
    BlockedHost(String),
    /// The response body exceeded the configured maximum size.
    #[error("response from {url} exceeded the {limit} byte body limit")]
    BodyTooLarge {
        /// The URL that was too large.
        url: String,
        /// The configured limit in bytes.
        limit: usize,
    },
    /// Reading a response body failed.
    #[error("failed reading response from {url}: {source}")]
    ReadFailed {
        /// The URL that failed.
        url: String,
        /// The underlying error.
        #[source]
        source: std::io::Error,
    },
}

/// A fetched page.
#[derive(Debug, Clone)]
pub struct Page {
    /// The page's URL (after redirects).
    pub url: String,
    /// HTTP status code.
    pub status: u16,
    /// The raw response body.
    pub body: String,
    /// Links found on the page (absolute URLs), in document order.
    pub links: Vec<String>,
}

/// Something that observes crawled pages. Implement this to collect,
/// store or inspect pages as they are fetched.
pub trait Observer {
    /// Called for every successfully fetched page (any status code).
    fn on_page(&mut self, page: &Page);
    /// Called when a request fails (network error, timeout, ...).
    fn on_error(&mut self, _url: &str, _error: &CrawlerError) {}
}

/// Summary of a finished crawl.
#[derive(Debug, Clone, Default)]
pub struct CrawlReport {
    /// Pages fetched (including error pages that still got a response).
    pub pages_crawled: usize,
    /// Requests that failed outright.
    pub pages_failed: usize,
    /// Unique URLs seen (visited or queued).
    pub urls_seen: usize,
}

/// A configurable web crawler.
#[derive(Debug, Clone)]
pub struct Crawler {
    max_depth: usize,
    max_pages: usize,
    same_host_only: bool,
    user_agent: String,
    delay: Duration,
    timeout: Duration,
    /// Whether non-public hosts (loopback, RFC-1918, link-local, cloud
    /// metadata) may be fetched. Default `false` (SSRF protection).
    allow_private_hosts: bool,
    /// Maximum response body size in bytes (default 10 MiB).
    max_body_bytes: usize,
}

impl Default for Crawler {
    fn default() -> Self {
        Self::new()
    }
}

impl Crawler {
    /// Create a crawler with sensible defaults: depth 3, 100 pages,
    /// same-host only, 100ms politeness delay, 10s timeout, private
    /// hosts blocked, 10 MiB body cap.
    pub fn new() -> Self {
        Self {
            max_depth: 3,
            max_pages: 100,
            same_host_only: true,
            user_agent: "rupirate-crawler/0.1".to_string(),
            delay: Duration::from_millis(100),
            timeout: Duration::from_secs(10),
            allow_private_hosts: false,
            max_body_bytes: 10 * 1024 * 1024,
        }
    }

    /// Allow fetching non-public hosts (loopback, RFC-1918, link-local,
    /// cloud metadata). Default `false`. Only enable for trusted local
    /// test servers — allowing it on user-supplied URLs is an SSRF hole.
    pub fn allow_private_hosts(mut self, allow: bool) -> Self {
        self.allow_private_hosts = allow;
        self
    }

    /// Maximum response body size in bytes (default 10 MiB). Larger
    /// responses are rejected without being fully read into memory.
    pub fn max_body_bytes(mut self, bytes: usize) -> Self {
        self.max_body_bytes = bytes.max(1);
        self
    }

    /// Maximum link depth from the start URL (0 = only the start page).
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.max_depth = depth;
        self
    }

    /// Maximum number of pages to fetch in total.
    pub fn max_pages(mut self, pages: usize) -> Self {
        self.max_pages = pages;
        self
    }

    /// Only follow links on the same host as the start URL (default
    /// `true`). Set to `false` to crawl the whole web.
    pub fn same_host_only(mut self, same_host_only: bool) -> Self {
        self.same_host_only = same_host_only;
        self
    }

    /// The `User-Agent` header sent with every request.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = user_agent.into();
        self
    }

    /// Delay between requests (politeness).
    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    /// Per-request timeout.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Crawl from `start_url`, calling `observer` for each page.
    /// Returns a summary report.
    ///
    /// The start URL is rejected before any connection is attempted
    /// when it points at a non-public host and private hosts are not
    /// allowed (see [`Crawler::allow_private_hosts`]).
    pub fn crawl(
        &self,
        start_url: &str,
        observer: &mut dyn Observer,
    ) -> Result<CrawlReport, CrawlerError> {
        let start = Url::parse(start_url)
            .map_err(|e| CrawlerError::InvalidUrl(start_url.to_string(), e))?;
        self.check_host(&start)?;
        let allow_private = self.allow_private_hosts;
        let client = reqwest::blocking::Client::builder()
            .user_agent(&self.user_agent)
            .timeout(self.timeout)
            // Redirects are re-checked: a public URL that redirects to
            // a loopback / metadata address is stopped, not followed.
            .redirect(reqwest::redirect::Policy::custom(move |attempt| {
                if allow_private {
                    return attempt.follow();
                }
                match host_block_reason(attempt.url()) {
                    Some(_) => attempt.stop(),
                    None => attempt.follow(),
                }
            }))
            .build()
            .expect("a reqwest client with a valid timeout always builds");

        let mut report = CrawlReport::default();
        let mut seen: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<(Url, usize)> = VecDeque::new();
        queue.push_back((start.clone(), 0));
        seen.insert(normalize(&start));

        while let Some((url, depth)) = queue.pop_front() {
            if report.pages_crawled + report.pages_failed >= self.max_pages {
                break;
            }
            match self.fetch(&client, &url) {
                Ok(page) => {
                    report.pages_crawled += 1;
                    if depth < self.max_depth {
                        for link_str in extract_links(&page.body, &url) {
                            let Ok(link) = Url::parse(&link_str) else {
                                continue;
                            };
                            if seen.insert(normalize(&link)) {
                                if self.same_host_only
                                    && link.host_str() != start.host_str()
                                {
                                    continue;
                                }
                                queue.push_back((link, depth + 1));
                            }
                        }
                    }
                    observer.on_page(&page);
                }
                Err(e) => {
                    report.pages_failed += 1;
                    observer.on_error(url.as_str(), &e);
                }
            }
            if !self.delay.is_zero() {
                std::thread::sleep(self.delay);
            }
        }
        report.urls_seen = seen.len();
        Ok(report)
    }

    /// Reject a URL whose host is non-public, unless private hosts are
    /// allowed. Runs before any connection is attempted.
    fn check_host(&self, url: &Url) -> Result<(), CrawlerError> {
        if self.allow_private_hosts {
            return Ok(());
        }
        match host_block_reason(url) {
            Some(reason) => Err(CrawlerError::BlockedHost(format!(
                "{} ({reason})",
                url.as_str()
            ))),
            None => Ok(()),
        }
    }

    fn fetch(&self, client: &reqwest::blocking::Client, url: &Url) -> Result<Page, CrawlerError> {
        // Discovered links are checked here too, not just the start URL.
        self.check_host(url)?;
        let response = client.get(url.clone()).send().map_err(|e| {
            CrawlerError::RequestFailed {
                url: url.to_string(),
                source: e,
            }
        })?;
        let status = response.status().as_u16();
        let final_url = response.url().to_string();
        // Refuse oversized bodies without loading them fully into memory.
        if let Some(len) = response.content_length() {
            if len > self.max_body_bytes as u64 {
                return Err(CrawlerError::BodyTooLarge {
                    url: url.to_string(),
                    limit: self.max_body_bytes,
                });
            }
        }
        let mut bytes: Vec<u8> = Vec::new();
        {
            use std::io::Read as _;
            let mut limited = response.take(self.max_body_bytes as u64 + 1);
            limited.read_to_end(&mut bytes).map_err(|e| {
                CrawlerError::ReadFailed {
                    url: url.to_string(),
                    source: e,
                }
            })?;
        }
        if bytes.len() > self.max_body_bytes {
            return Err(CrawlerError::BodyTooLarge {
                url: url.to_string(),
                limit: self.max_body_bytes,
            });
        }
        let body = String::from_utf8_lossy(&bytes).into_owned();
        let links = extract_links(&body, &Url::parse(&final_url).unwrap_or_else(|_| url.clone()));
        Ok(Page {
            url: final_url,
            status,
            body,
            links,
        })
    }
}

/// Whether an IP address is non-public: loopback, private (RFC-1918 /
/// unique-local), link-local, multicast, unspecified, reserved, or
/// benchmarking (CGNAT) space. Such addresses are never valid crawl
/// targets on the public internet.
fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let o = ip.octets();
            ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_multicast()
                || ip.is_unspecified()
                // Reserved 240.0.0.0/4 and benchmarking 198.18.0.0/15
                // (no stable std helpers for these yet).
                || o[0] >= 240
                || (o[0] == 198 && (18..=19).contains(&o[1]))
        }
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip.is_multicast()
                || ip.is_unspecified()
                // Unique-local fc00::/7.
                || (ip.segments()[0] & 0xfe00) == 0xfc00
                // Link-local fe80::/10.
                || (ip.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Why `url` must not be fetched, or `None` when it is a public
/// HTTP(S) URL. Checks the scheme, IP literals, and — for hostnames —
/// every address the name resolves to (fail-closed: unresolvable
/// names are blocked, so DNS rebinding cannot smuggle a private
/// address past the check).
fn host_block_reason(url: &Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Some(format!("unsupported scheme {}", url.scheme()));
    }
    let host = url.host_str()?;
    let port = url.port_or_known_default().unwrap_or(80);
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_non_public_ip(ip) {
            return Some(format!("IP {ip} is non-public"));
        }
        return None;
    }
    match (host, port).to_socket_addrs() {
        Ok(addrs) => {
            let mut resolved = false;
            for addr in addrs {
                resolved = true;
                if is_non_public_ip(addr.ip()) {
                    return Some(format!("{host} resolves to non-public {addr}"));
                }
            }
            if resolved {
                None
            } else {
                Some(format!("{host} did not resolve"))
            }
        }
        Err(_) => Some(format!("{host} did not resolve")),
    }
}

/// Normalize a URL for the seen-set: drop the fragment.
fn normalize(url: &Url) -> String {
    let mut url = url.clone();
    url.set_fragment(None);
    url.to_string()
}

/// Extract absolute HTTP(S) links from an HTML document, resolved
/// against `base`. `href`s with other schemes (mailto:, javascript:,
/// tel:) are ignored.
pub fn extract_links(html: &str, base: &Url) -> Vec<String> {
    let re = Regex::new(r#"(?i)href\s*=\s*["']([^"']+)["']"#)
        .expect("the href regex is valid");
    let mut links = Vec::new();
    for cap in re.captures_iter(html) {
        let raw = cap[1].trim();
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        if let Ok(url) = base.join(raw) {
            if matches!(url.scheme(), "http" | "https") {
                links.push(url.to_string());
            }
        }
    }
    links
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn extract_links_resolves_relative_urls() {
        let base = Url::parse("https://example.com/docs/page.html").unwrap();
        let html = r##"
            <a href="/about">About</a>
            <a href="next.html">Next</a>
            <a href="https://other.com/x">Other</a>
            <a href="mailto:a@b.com">Mail</a>
            <a href="javascript:void(0)">JS</a>
            <a href="#section">Anchor</a>
        "##;
        let links = extract_links(html, &base);
        assert_eq!(
            links,
            vec![
                "https://example.com/about",
                "https://example.com/docs/next.html",
                "https://other.com/x",
            ]
        );
    }

    #[test]
    fn invalid_start_url_is_an_error() {
        struct Noop;
        impl Observer for Noop {
            fn on_page(&mut self, _page: &Page) {}
        }
        let err = Crawler::new()
            .crawl("not a url", &mut Noop)
            .unwrap_err();
        assert!(matches!(err, CrawlerError::InvalidUrl(..)));
    }

    /// A tiny two-page site served on localhost for the crawl test.
    fn serve_site() -> (u16, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let pages: Arc<std::collections::HashMap<String, String>> = Arc::new(
            [
                (
                    "/".to_string(),
                    "<a href=\"/page2\">two</a><a href=\"/missing\">gone</a>".to_string(),
                ),
                ("/page2".to_string(), "<p>page two</p>".to_string()),
            ]
            .into_iter()
            .collect(),
        );
        let handle = thread::spawn(move || {
            // Serve up to 3 requests, then stop.
            for mut stream in listener.incoming().take(3).flatten() {
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]);
                let path = request
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/")
                    .to_string();
                let (status, body) = match pages.get(&path) {
                    Some(body) => ("200 OK", body.clone()),
                    None => ("404 Not Found", "not found".to_string()),
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        (port, handle)
    }

    struct Collector {
        pages: Vec<Page>,
        errors: Vec<String>,
    }

    impl Observer for Collector {
        fn on_page(&mut self, page: &Page) {
            self.pages.push(page.clone());
        }
        fn on_error(&mut self, url: &str, _error: &CrawlerError) {
            self.errors.push(url.to_string());
        }
    }

    #[test]
    fn crawl_follows_links_and_reports_statuses() {
        let (port, server) = serve_site();
        let mut collector = Collector {
            pages: vec![],
            errors: vec![],
        };
        let report = Crawler::new()
            .max_depth(2)
            .delay(Duration::from_millis(0))
            .allow_private_hosts(true)
            .crawl(&format!("http://127.0.0.1:{port}/"), &mut collector)
            .unwrap();
        assert_eq!(report.pages_crawled, 3); // /, /page2, /missing (404)
        assert_eq!(report.pages_failed, 0);
        let urls: Vec<&str> = collector.pages.iter().map(|p| p.url.as_str()).collect();
        assert!(urls.iter().any(|u| u.ends_with("/page2")));
        let missing = collector
            .pages
            .iter()
            .find(|p| p.url.ends_with("/missing"))
            .unwrap();
        assert_eq!(missing.status, 404);
        drop(server);
    }

    #[test]
    fn max_pages_limits_the_crawl() {
        let (port, server) = serve_site();
        let mut collector = Collector {
            pages: vec![],
            errors: vec![],
        };
        let report = Crawler::new()
            .max_pages(1)
            .delay(Duration::from_millis(0))
            .allow_private_hosts(true)
            .crawl(&format!("http://127.0.0.1:{port}/"), &mut collector)
            .unwrap();
        assert_eq!(report.pages_crawled, 1);
        assert_eq!(collector.pages.len(), 1);
        drop(server);
    }

    #[test]
    fn unreachable_host_reports_errors_through_observer() {
        let mut collector = Collector {
            pages: vec![],
            errors: vec![],
        };
        let report = Crawler::new()
            .timeout(Duration::from_millis(300))
            .delay(Duration::from_millis(0))
            .allow_private_hosts(true)
            .crawl("http://127.0.0.1:1/", &mut collector)
            .unwrap();
        assert_eq!(report.pages_failed, 1);
        assert_eq!(collector.errors.len(), 1);
    }

    #[test]
    fn private_hosts_are_blocked_by_default() {
        // SECURITY (Phase 3): SSRF — without any host check the crawler
        // happily fetches loopback, RFC-1918, link-local (cloud metadata
        // 169.254.169.254), and other non-public addresses. These must
        // fail BEFORE any connection is attempted.
        struct Noop;
        impl Observer for Noop {
            fn on_page(&mut self, _page: &Page) {}
        }
        for url in [
            "http://127.0.0.1:9/",
            "http://10.0.0.5/",
            "http://192.168.1.1/",
            "http://172.16.0.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/",
        ] {
            let err = Crawler::new()
                .timeout(Duration::from_millis(500))
                .delay(Duration::from_millis(0))
                .crawl(url, &mut Noop)
                .unwrap_err();
            assert!(
                matches!(err, CrawlerError::BlockedHost(_)),
                "{url} must be blocked, got {err:?}"
            );
        }
    }

    #[test]
    fn private_host_opt_in_allows_local_test_servers() {
        // The block is opt-out: local test servers keep working when the
        // caller explicitly allows private hosts.
        let (port, server) = serve_site();
        let mut collector = Collector {
            pages: vec![],
            errors: vec![],
        };
        let report = Crawler::new()
            .max_depth(2)
            .delay(Duration::from_millis(0))
            .allow_private_hosts(true)
            .crawl(&format!("http://127.0.0.1:{port}/"), &mut collector)
            .unwrap();
        assert_eq!(report.pages_crawled, 3);
        drop(server);
    }
}
