use std::time::Duration;

use laravel::cache;
use laravel::http::Request;
use laravel::time::ExactDuration;
use serde::{Deserialize, Serialize};

use crate::config::ResponseCacheConfig;

/// One cached response: status, headers, and body bytes.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CachedResponse {
    /// HTTP status code.
    pub status: u16,
    /// Response headers (name, value), excluding `set-cookie`.
    pub headers: Vec<(String, String)>,
    /// Response body bytes.
    pub body: Vec<u8>,
}

impl CachedResponse {
    /// `true` when the cached response must not be served (e.g. it says
    /// `Cache-Control: no-store`).
    pub fn is_no_store(&self) -> bool {
        self.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("cache-control")
                && (value.contains("no-store") || value.contains("no-cache"))
        })
    }

    /// `true` when the response belongs to one user and must never be
    /// shared through the cache: it sets a cookie, or it is marked
    /// `Cache-Control: private`. Such responses must neither be stored
    /// nor served from the cache, even when they were cached before
    /// this check existed.
    pub fn is_private(&self) -> bool {
        self.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("set-cookie")
                || (name.eq_ignore_ascii_case("cache-control")
                    && value.to_ascii_lowercase().contains("private"))
        })
    }
}

/// Full-page response cache, backed by the application's cache store.
///
/// The middleware uses this; handlers and commands can use it directly to
/// warm, forget, or flush entries.
#[derive(Clone, Debug)]
pub struct ResponseCache {
    enabled: bool,
    ttl_secs: u64,
    prefix: String,
    add_cache_header: bool,
    max_body_bytes: usize,
}

impl ResponseCache {
    /// Build from the package config section.
    pub fn new(config: &ResponseCacheConfig) -> Self {
        Self {
            enabled: config.enabled,
            ttl_secs: config.ttl_secs.max(1),
            prefix: config.prefix.clone(),
            add_cache_header: config.add_cache_header,
            max_body_bytes: config.max_body_bytes.max(1),
        }
    }

    /// Whether caching is switched on.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// The TTL applied to new entries.
    pub fn ttl(&self) -> Duration {
        Duration::from_secs(self.ttl_secs)
    }

    /// Whether responses get an `X-Cache: HIT|MISS` header.
    pub fn adds_cache_header(&self) -> bool {
        self.add_cache_header
    }

    /// Maximum body size the middleware will buffer for caching.
    pub fn max_body_bytes(&self) -> usize {
        self.max_body_bytes
    }

    /// The cache key for a method + URL pair (same format as [`Self::key_for`]).
    ///
    /// The query string is stripped from the URL before keying: secrets
    /// in query strings (password-reset links, signed URLs) must never
    /// persist in the cache table via the cache key, and two URLs that
    /// differ only in their query string are the same cache entry.
    pub fn key_for_url(&self, method: &str, url: &str) -> String {
        let without_query = url.split(['?', '#']).next().unwrap_or(url);
        format!("{}:{}:{}", self.prefix, method, without_query)
    }

    /// The cache key for a request: method + URL *without* the query
    /// string, under the prefix. Different query strings are the same
    /// entry (see [`Self::key_for_url`]).
    pub fn key_for(&self, request: &Request) -> String {
        self.key_for_url(request.method().as_str(), &request.url())
    }

    /// Only GET and HEAD requests are cacheable.
    pub fn is_cacheable_method(request: &Request) -> bool {
        request.method() == http::Method::GET || request.method() == http::Method::HEAD
    }

    /// Whether a request may be served from, or stored into, the shared
    /// cache. Requests carrying credentials — an `Authorization` header
    /// or any `Cookie` header — must bypass the cache entirely: the
    /// cache key is method + URL only, so a response cached for a
    /// signed-in user would otherwise be served to a guest (and a
    /// guest's response to a signed-in user). Empty header values count
    /// as absent.
    pub fn is_cacheable_request(authorization: Option<&str>, cookie: Option<&str>) -> bool {
        let blank = |value: Option<&str>| value.is_none_or(|v| v.trim().is_empty());
        blank(authorization) && blank(cookie)
    }

    /// Only plain 200 responses are cached.
    pub fn is_cacheable_status(status: u16) -> bool {
        status == 200
    }

    /// Look a cached response up.
    pub async fn get(&self, key: &str) -> laravel::Result<Option<CachedResponse>> {
        cache::get(key).await
    }

    /// Store a response under `key` for the configured TTL.
    pub async fn put(&self, key: &str, response: &CachedResponse) -> laravel::Result<()> {
        cache::put(key, response, ExactDuration::from(self.ttl())).await
    }

    /// Forget one entry. Returns `true` when something was removed.
    pub async fn forget(&self, key: &str) -> laravel::Result<bool> {
        cache::forget(key).await
    }

    /// Forget the entry for a request's URL.
    pub async fn forget_request(&self, request: &Request) -> laravel::Result<bool> {
        let key = self.key_for(request);
        self.forget(&key).await
    }

    /// Clear every cached response (flushes the whole default cache store).
    pub async fn flush(&self) -> laravel::Result<()> {
        cache::flush().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache() -> ResponseCache {
        ResponseCache::new(&ResponseCacheConfig {
            enabled: true,
            ttl_secs: 60,
            prefix: "test-cache".to_string(),
            add_cache_header: true,
            max_body_bytes: 16_777_216,
        })
    }

    #[test]
    fn no_store_responses_are_detected() {
        let response = CachedResponse {
            status: 200,
            headers: vec![(
                "cache-control".to_string(),
                "no-store, max-age=0".to_string(),
            )],
            body: vec![],
        };
        assert!(response.is_no_store());
        let plain = CachedResponse {
            status: 200,
            headers: vec![],
            body: vec![],
        };
        assert!(!plain.is_no_store());
    }

    #[test]
    fn cacheable_status_is_200_only() {
        assert!(ResponseCache::is_cacheable_status(200));
        assert!(!ResponseCache::is_cacheable_status(201));
        assert!(!ResponseCache::is_cacheable_status(404));
        assert!(!ResponseCache::is_cacheable_status(500));
    }

    #[test]
    fn ttl_and_flags_come_from_config() {
        let cache = cache();
        assert!(cache.is_enabled());
        assert_eq!(cache.ttl(), Duration::from_secs(60));
        assert!(cache.adds_cache_header());
    }

    #[test]
    fn cache_key_excludes_the_query_string() {
        // M11 (QA): secrets in query strings (password-reset links,
        // signed URLs) must never persist in the cache table via the
        // cache key. Different query strings are the same entry.
        let cache = cache();
        let secret = cache.key_for_url(
            "GET",
            "http://127.0.0.1:8000/blog?leak=CANARY_SECRET_TOKEN",
        );
        let other = cache.key_for_url("GET", "http://127.0.0.1:8000/blog?page=2");
        let plain = cache.key_for_url("GET", "http://127.0.0.1:8000/blog");
        assert_eq!(secret, other);
        assert_eq!(secret, plain);
        assert!(!secret.contains("CANARY_SECRET_TOKEN"));
        assert!(!secret.contains('?'));
    }

    #[test]
    fn authenticated_requests_are_never_cacheable() {
        // SECURITY (Phase 3): the cache key is method+URL only, so an
        // authed response cached under a URL would be served to guests.
        // Any request carrying credentials must bypass the cache.
        assert!(ResponseCache::is_cacheable_request(None, None));
        assert!(ResponseCache::is_cacheable_request(Some(""), Some("")));
        assert!(!ResponseCache::is_cacheable_request(
            Some("Bearer secret-token"),
            None
        ));
        assert!(!ResponseCache::is_cacheable_request(
            None,
            Some("session=abc123")
        ));
        assert!(!ResponseCache::is_cacheable_request(
            Some("Basic dXNlcjpwYXNz"),
            Some("session=abc123")
        ));
    }

    #[test]
    fn private_or_cookie_setting_responses_are_never_stored_or_served() {
        // SECURITY (Phase 3): a response that sets a cookie or is marked
        // private belongs to one user; storing it would leak it to the
        // next visitor of the same URL.
        let with_cookie = CachedResponse {
            status: 200,
            headers: vec![("set-cookie".to_string(), "session=abc; Path=/".to_string())],
            body: vec![],
        };
        assert!(with_cookie.is_private());
        let private = CachedResponse {
            status: 200,
            headers: vec![(
                "cache-control".to_string(),
                "private, max-age=0".to_string(),
            )],
            body: vec![],
        };
        assert!(private.is_private());
        let public = CachedResponse {
            status: 200,
            headers: vec![(
                "cache-control".to_string(),
                "public, max-age=60".to_string(),
            )],
            body: vec![],
        };
        assert!(!public.is_private());
        assert!(!public.is_no_store());
    }
}
