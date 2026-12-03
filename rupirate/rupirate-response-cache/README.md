# rupirate-response-cache

Full-page response caching for Laravel Rust — Spatie
`spatie/laravel-responsecache` style. GET/HEAD responses are stored in
the application cache and served on repeat requests.

## Install

```toml
[dependencies]
rupirate-response-cache = { path = "../rupirate/rupirate-response-cache" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


Register the provider in `src/app.rs`, then add the middleware — providers
cannot register middleware themselves, so this step is explicit, exactly
like adding middleware to the kernel in PHP Laravel:

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(rupirate_response_cache::ResponseCacheServiceProvider);
    })
    .with_middleware(|middleware, _| {
        middleware.web(|web| {
            web.append(rupirate_response_cache::cache_response);
        });
    })
```

## Behavior

- Only GET and HEAD requests, only `200` responses.
- Cache key is method + full URL, so different query strings are different
  entries.
- Repeat requests get the stored response with `X-Cache: HIT`
  (first request: `X-Cache: MISS`).
- Responses with `Cache-Control: no-store`/`no-cache` are never stored or
  served; `set-cookie` headers are never cached.
- A cache failure never fails the request — the handler just runs again.

## Commands

```bash
laravel response-cache:clear            # flush the whole response cache
laravel response-cache:forget https://example.com/pricing
```

## Direct use

```rust
use laravel::container::Inject;
use rupirate_response_cache::ResponseCache;

async fn warm(cache: Inject<ResponseCache>) -> laravel::Result<()> {
    cache.flush().await?;
    Ok(())
}
```

## Config

| Setting | Env | Default |
|---|---|---|
| `enabled` | `RESPONSE_CACHE_ENABLED` | `true` |
| `ttl_secs` | `RESPONSE_CACHE_TTL_SECS` | `3600` |
| `prefix` | `RESPONSE_CACHE_PREFIX` | `response-cache` |
| `add_cache_header` | `RESPONSE_CACHE_HEADER` | `true` |
