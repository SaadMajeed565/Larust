# rupirate-scout

Full-text search for Laravel Rust, in the shape of Laravel Scout: a value
turns into a searchable array, an engine stores it, and a query builder
searches it.

The framework already ships `database`, `meilisearch`, `typesense`, and
`turbopuffer` engines for its own `laravel::search`, and this package does
not duplicate them. It adds what the framework doesn't ship:

- a **standalone search layer** for any value (not just models): a
  `Searchable` trait, an `Engine` trait, a fluent query builder, and
  drivers for Meilisearch, Algolia, Typesense, plus an in-memory
  collection engine;
- an **`algolia` engine for `laravel::search`** — the driver the framework's
  own docs name as the "implement it yourself" example — so searchable
  models can use Algolia with `SEARCH_ENGINE=algolia`.

## Install

```toml
[dependencies]
rupirate-scout = { path = "../rupirate/rupirate-scout" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_scout::ScoutServiceProvider);
})
```

Note: the package enables the framework's `search` and `database-sqlite`
features. The framework's `search` pulls in bare `database`, which only
compiles with a database driver feature, so sqlite rides along.

## Standalone use

Make a value searchable:

```rust
use rupirate_scout::Searchable;
use serde_json::{Map, Value as Json, json};

struct Post { id: i64, title: String, published: bool }

impl Searchable for Post {
    fn searchable_key(&self) -> Json { json!(self.id) }

    fn to_searchable_array(&self) -> Map<String, Json> {
        serde_json::from_value(json!({ "title": self.title, "published": self.published })).unwrap()
    }
    // `searchable_as` defaults to `posts`.
}
```

Index and search it through the injected `Scout` service:

```rust
use laravel::container::Inject;
use rupirate_scout::{Operator, Scout};

async fn search_posts(scout: Inject<Scout>) -> laravel::Result<()> {
    scout.index_record(&post).await?;

    let found = scout.search("posts", "rust")
        .filter("published", Operator::Eq, true)
        .order_by("rank", true)
        .take(10)
        .get()
        .await?;
    // `found.hits` — keys, in the engine's order; `found.total` — all matches.
    Ok(())
}
```

Implement `Engine` for your own driver and pass it to `Scout::new`; the
trait is object-safe, so a `Scout` holds any engine behind `Arc<dyn Engine>`.

## Framework models on Algolia

Mark a model searchable as usual, then select the engine in
`src/config/search.rs`:

```rust
use laravel::config::search::{EngineConfig, Search};
use laravel::config::{self, Env};
use rupirate_scout::AlgoliaSettings;

#[config::section]
fn search(env: &Env) -> Search {
    Search {
        engine: EngineConfig::custom("algolia")
            .settings(AlgoliaSettings {
                app_id: env.get("ALGOLIA_APP_ID").unwrap_or_default(),
                api_key: env.get("ALGOLIA_API_KEY").unwrap_or_default(),
            })
            .into(),
        ..Search::from_env(env)
    }
}
```

Or skip the settings struct and set `SCOUT_DRIVER=algolia` with
`ALGOLIA_APP_ID` / `ALGOLIA_API_KEY` — the provider reads the scout config
as a fallback. Model creates/updates/deletes then sync to Algolia, and
`Post::search("rust")` reads from it, exactly like the built-in engines.
`search:index` pushes the index settings (text fields by weight,
filterable fields as facets).

Sorting note: Algolia sorts only through a replica index, so a search with
one sort reads the replica named `{index}_{field}_{asc|desc}`. A search
with more than one sort fails with a clear error.

## Configuration

| Env var | Default | What it does |
|---|---|---|
| `SCOUT_DRIVER` | `collection` | `collection`, `meilisearch`, `algolia`, or `typesense` |
| `SCOUT_PREFIX` | _(empty)_ | Prepended to every index name |
| `MEILISEARCH_HOST` | `http://127.0.0.1:7700` | Meilisearch server URL |
| `MEILISEARCH_KEY` | _(empty)_ | Meilisearch master or API key |
| `ALGOLIA_APP_ID` | _(empty)_ | Algolia application ID |
| `ALGOLIA_API_KEY` | _(empty)_ | Algolia API key |
| `TYPESENSE_HOST` | `localhost` | Typesense server host |
| `TYPESENSE_PORT` | `8108` | Typesense server port |
| `TYPESENSE_PROTOCOL` | `http` | `http` or `https` |
| `TYPESENSE_API_KEY` | _(empty)_ | Typesense API key |

## Commands

- `scout:flush <index>` — remove every document from one index.
- `scout:status` — show the driver and its configuration (secrets are
  never printed, only whether they are set).

## Engines

| Engine | Writes | Searches | Notes |
|---|---|---|---|
| `collection` | in-memory | term-frequency scoring | Default. No service; great for tests. |
| `meilisearch` | `POST /indexes/{uid}/documents` | `POST /indexes/{uid}/search` | Filter expressions, sorts, exact totals. |
| `algolia` | `POST /1/indexes/{name}/batch` | `POST /1/indexes/{name}/query` | Reads via the `-dsn` host; one sort via replica. |
| `typesense` | JSONL `POST /collections/{name}/documents/import` | `POST /collections/{name}/documents/search` | Learns `query_by` from indexed documents; flush reads ids in pages and deletes them. |

All HTTP drivers talk through the framework's HTTP client, so
`client::fake()` intercepts them in tests.

## What this package is not

It is not a second copy of `laravel::search`. For searchable models, use
the framework's search with its built-in engines; reach for this package
when you need Algolia, or when you need to search values that aren't
models.
