# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `Sitemap` builder: `add` / `add_url` / `add_all`, dedup, defaults from
  config, `to_xml`, `save`; `Url` with lastmod/changefreq/priority
  (priority clamped 0.0–1.0).
- `SitemapIndex` for `<sitemapindex>` documents.
- Same-host crawler (`crawler::crawl`): follows links, skips non-HTML
  and asset URLs, stops after `crawl_max_pages`.
- `GET /sitemap.xml` route, `sitemap:generate` command (`--output`,
  `--crawl`).
