# rupirate-site-search

Site search for Laravel Rust — Spatie `spatie/laravel-site-search`
style. Index pages and models in an in-memory inverted index and search
them, with title matches ranked above content matches.

## Install

```toml
[dependencies]
rupirate-site-search = { path = "../rupirate/rupirate-site-search" }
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
    providers.add(rupirate_site_search::SiteSearchServiceProvider);
})
```

A `GET /search?q=…` JSON route is registered.

## Usage

Index content anywhere — a seeder, a command, a model hook:

```rust
use rupirate_site_search::{Document, Searchable, SiteSearch};

// Directly:
search.index(Document::new("post-1", "Hello World", "The body…", "/posts/1"));

// Or from models:
impl Searchable for Post {
    fn search_document(&self) -> Document {
        Document::new(format!("post-{}", self.id), &self.title, &self.body, format!("/posts/{}", self.id))
            .kind("post")
    }
}
search.index_searchable(posts);
```

Search:

```rust
let results = search.search("rust laravel");
for hit in results {
    println!("{} ({}) — {}", hit.document.title, hit.score, hit.document.url);
}
```

Search terms are ANDed; every term must appear in a document. Title
matches score `title_boost` (default 3) per occurrence, content matches
1. Stopwords and short terms are skipped when indexing and searching.

## Commands

```bash
laravel site-search:stats   # how many documents are indexed
laravel site-search:clear   # empty the index
laravel site-search:save    # persist the index to JSON
laravel site-search:load    # load the index back from JSON
```

The index lives in memory (per process). Use `site-search:save` /
`site-search:load` (or `save_to_file` / `load_from_file`) to persist it
across restarts.

## Config

| Setting | Env | Default |
|---|---|---|
| `title_boost` | `SITE_SEARCH_TITLE_BOOST` | `3` |
| `results_limit` | `SITE_SEARCH_RESULTS_LIMIT` | `10` |
| `min_term_length` | `SITE_SEARCH_MIN_TERM_LENGTH` | `2` |
| `index_path` | `SITE_SEARCH_INDEX_PATH` | `storage/app/site-search-index.json` |
