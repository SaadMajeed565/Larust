use axum::body::Body;
use laravel::container::Inject;
use laravel::http::{middleware, Next, Request, Response};

use crate::response_cache::{CachedResponse, ResponseCache};

/// Cache full GET/HEAD responses in the application cache.
///
/// The cache key is method + URL (without the query string) only, so
/// this middleware must never cache a request that carries credentials
/// (`Authorization` or `Cookie` headers), and must never store or serve
/// a response that sets a cookie or is marked `Cache-Control: private`
/// — otherwise a signed-in user's page would be served to the next
/// guest asking for the same URL. Prefer it on public, anonymous route
/// groups; do not append it to a whole `web` group that serves
/// signed-in pages. Note that two URLs differing only in their query
/// string share one cache entry, by design: query strings can carry
/// secrets (password-reset links, signed URLs) that must never persist
/// in the cache table via the cache key.
#[middleware]
pub async fn cache_response(
    cache: Inject<ResponseCache>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let cache = &*cache;
    if !cache.is_enabled()
        || !ResponseCache::is_cacheable_method(&request)
        || !ResponseCache::is_cacheable_request(
            request.header("authorization"),
            request.header("cookie"),
        )
    {
        return Ok(next.run(request).await);
    }

    let key = cache.key_for(&request);
    if let Ok(Some(cached)) = cache.get(&key).await {
        if !cached.is_no_store() && !cached.is_private() {
            return Ok(restore(cached, cache));
        }
    }

    let response = next.run(request).await;
    let status = response.status().as_u16();
    let http_response = response.into_http();
    let (mut parts, body) = http_response.into_parts();
    // Cap buffered body size so a huge public page cannot OOM the worker.
    let bytes = axum::body::to_bytes(body, cache.max_body_bytes())
        .await
        .map_err(|e| laravel::Error::msg(format!("response body exceeds cache limit: {e}")))?;

    if ResponseCache::is_cacheable_status(status) {
        let cached = CachedResponse {
            status,
            headers: parts
                .headers
                .iter()
                .filter(|(name, _)| name.as_str() != "set-cookie")
                .map(|(name, value)| (name.to_string(), value.to_str().unwrap_or("").to_string()))
                .collect(),
            body: bytes.to_vec(),
        };
        if !cached.is_no_store() && !cached.is_private() {
            // A cache failure must not fail the request.
            let _ = cache.put(&key, &cached).await;
        }
    }

    if cache.adds_cache_header() {
        parts
            .headers
            .insert("x-cache", http::header::HeaderValue::from_static("MISS"));
    }
    Ok(Response::from_http(http::Response::from_parts(
        parts,
        Body::from(bytes),
    )))
}

fn restore(cached: CachedResponse, cache: &ResponseCache) -> Response {
    let mut builder = http::Response::builder().status(cached.status);
    for (name, value) in &cached.headers {
        if let (Ok(name), Ok(value)) = (
            http::header::HeaderName::from_bytes(name.as_bytes()),
            http::header::HeaderValue::from_str(value),
        ) {
            builder = builder.header(name, value);
        }
    }
    if cache.adds_cache_header() {
        builder = builder.header("x-cache", "HIT");
    }
    Response::from_http(
        builder
            .body(Body::from(cached.body))
            .expect("cached response builds"),
    )
}
