# Changelog

## 0.1.0 — 2026-12-02

- Standalone search layer: `Searchable` trait, object-safe `Engine` trait,
  fluent `Query` builder (`filter` / `order_by` / `offset` / `take`),
  `Document` / `Hit` / `Results`.
- Engines: in-memory `CollectionEngine` (term-frequency scoring, the
  default), `MeilisearchEngine`, `AlgoliaEngine`, `TypesenseEngine` — all
  over the framework's HTTP client, so `client::fake()` intercepts them.
- `AlgoliaFrameworkEngine`: an `algolia` engine for the framework's own
  `laravel::search`, registered by the provider; syncs searchable models
  and pushes index settings from their marks. Algolia sorts through the
  `{index}_{field}_{asc|desc}` replica convention.
- `Scout` service, `ScoutConfig` section (`SCOUT_DRIVER`, `SCOUT_PREFIX`,
  per-engine host/key env vars), `scout:flush` and `scout:status`
  commands.
