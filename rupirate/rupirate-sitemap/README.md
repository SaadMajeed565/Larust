# rupirate-sitemap

XML sitemaps for Laravel Rust — Spatie `spatie/laravel-sitemap` style.
Build a sitemap by hand, or crawl the site and generate one.

## Install

```toml
[dependencies]
rupirate-sitemap = { path = "../rupirate/rupirate-sitemap" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


Register the provider in `src/app.rs`:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_sitemap::SitemapServiceProvider);
})
```

A `GET /sitemap.xml` route serves the sitemap.

## Usage

```rust
use rupirate_sitemap::{Changefreq, Sitemap, Url};

// By hand:
let sitemap = Sitemap::new("https://example.com")
    .add_url("/")
    .add(
        Url::new("https://example.com/about")
            .lastmod("2026-12-01")
            .changefreq(Changefreq::Monthly)
            .priority(0.8),
    );
let xml = sitemap.to_xml();
sitemap.save(None)?; // writes the configured path

// Via the service (shared, so the route sees what you added):
sitemap.add_url_mut("/pricing");

// Crawl the site instead:
let report = rupirate_sitemap::crawler::crawl(&sitemap, 200).await?;
```

From the console:

```bash
laravel sitemap:generate                      # write the configured path
laravel sitemap:generate --output sitemap.xml
laravel sitemap:generate --crawl              # crawl first, then write
```

`SitemapIndex` builds a `<sitemapindex>` for sites with several
sitemap files:

```rust
use rupirate_sitemap::SitemapIndex;

let xml = SitemapIndex::new()
    .add("https://example.com/sitemap-posts.xml", Some("2026-12-01".into()))
    .add("https://example.com/sitemap-pages.xml", None)
    .to_xml();
```

The crawler follows same-host links only, skips non-HTML responses and
asset URLs, and stops after `crawl_max_pages` fetches.

## Config

| Setting | Env | Default |
|---|---|---|
| `base_url` | `SITEMAP_BASE_URL` | `http://localhost` |
| `default_changefreq` | `SITEMAP_DEFAULT_CHANGEFREQ` | `weekly` |
| `default_priority` | `SITEMAP_DEFAULT_PRIORITY` | `0.5` |
| `path` | `SITEMAP_PATH` | `public/sitemap.xml` |
| `crawl_max_pages` | `SITEMAP_CRAWL_MAX_PAGES` | `200` |
