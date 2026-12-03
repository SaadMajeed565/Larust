use laravel::config::Section;

/// Configuration for the response-cache package.
#[derive(Clone, Section)]
pub struct ResponseCacheConfig {
    /// Master switch: when false, the middleware passes everything through.
    #[env("RESPONSE_CACHE_ENABLED", default = true)]
    pub enabled: bool,
    /// How long a cached response lives, in seconds.
    #[env("RESPONSE_CACHE_TTL_SECS", default = 3600)]
    pub ttl_secs: u64,
    /// Prefix for cache keys.
    #[env("RESPONSE_CACHE_PREFIX", default = "response-cache")]
    pub prefix: String,
    /// Add an `X-Cache: HIT|MISS` header to responses.
    #[env("RESPONSE_CACHE_HEADER", default = true)]
    pub add_cache_header: bool,
    /// Maximum response body size (bytes) the middleware will buffer and
    /// cache. Oversized responses fail closed instead of unbounded RAM use.
    #[env("RESPONSE_CACHE_MAX_BODY_BYTES", default = 16_777_216)]
    pub max_body_bytes: usize,
}
