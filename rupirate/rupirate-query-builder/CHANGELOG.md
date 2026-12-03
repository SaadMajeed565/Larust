# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `QueryParams::from_query_str`: filters (exact, operator, comma lists),
  sorts, includes, sparse fieldsets, pagination; percent-decoding.
- `QueryBuilder<T>`: `AllowedFilter` (exact/partial/custom),
  `AllowedSort` (by_key/custom), `get`/`paginate` with `Page<T>` JSON meta.
- `QueryBuilderService`: `from_request` / `from_query_str` / `builder`
  with configured page-size defaults.
