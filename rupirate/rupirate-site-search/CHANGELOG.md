# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `SiteSearch` in-memory inverted index: `index` / `index_items` /
  `index_searchable`, `remove`, `clear`, ANDed `search` with title boost
  and stopwords, JSON `save_to_file` / `load_from_file`.
- `Document` + `Searchable` trait for models.
- `GET /search?q=…` JSON route.
- `site-search:stats`, `site-search:clear`, `site-search:save`,
  `site-search:load` commands.
