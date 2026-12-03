# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `cache_response` middleware: caches GET/HEAD 200 responses in the app
  cache, serves repeats with `X-Cache: HIT`, skips `no-store` responses
  and `set-cookie` headers.
- `ResponseCache` service: `key_for`, `get`, `put`, `forget`,
  `forget_request`, `flush`.
- `response-cache:clear` and `response-cache:forget` commands.
