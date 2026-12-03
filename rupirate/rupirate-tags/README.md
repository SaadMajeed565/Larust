# rupirate-tags

Tag models for Laravel Rust — Spatie `spatie/laravel-tags` style.

## Install

```toml
[dependencies]
rupirate-tags = { path = "../rupirate/rupirate-tags" }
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
    providers.add(rupirate_tags::TagsServiceProvider);
})
```

Then run `laravel migrate` to create the `tags` / `taggables` tables.
(The package enables the `database-sqlite` driver; if your app uses
Postgres or MySQL, add that driver feature to `laravel-rust` too —
the SQL in this package is portable.)

## Usage

```rust
use rupirate_tags::TagService;

// Attach by name — tags are created on demand:
service.attach_names("posts", post_id, &["rust", "laravel"], None).await?;

// Replace a model's tags, reporting what changed:
let changes = service.sync_names("posts", post_id, &["rust"], None).await?;

// Find models by tag:
let ids = service.with_any_tags("posts", &["rust", "php"], None).await?;
let ids = service.with_all_tags("posts", &["rust", "php"], None).await?;
```

Tags have an optional type (e.g. `category` vs `topic` — same name,
different type, different tag). Pass the type as the last argument;
`None` uses the configured default type (empty = untyped).

Add tagging to your own models with `HasTags`:

```rust
use rupirate_tags::HasTags;

impl HasTags for Post {
    fn taggable_type(&self) -> &'static str { "posts" }
    fn taggable_id(&self) -> i64 { self.id }
}

let tags = post.tags(&service).await?;
post.attach_tags(&service, &["rust"], None).await?;
```

Any model is taggable through its (type, id) pair — no fixed list of
parent types is needed (the framework's `#[morph_to_many]` would
require one). The `TagModel` (`#[model]`, table `tags`) is available
for typed ORM queries: `TagModel::query().filter(TagModel::slug.eq("rust"))…`.

The default store is in-memory. For persistence, build the service
with the database store:

```rust
use rupirate_tags::{DbTagStore, TagService};
use std::sync::Arc;

let service = TagService::with_store(Arc::new(DbTagStore::new()), &config);
```

## Commands

```bash
laravel tags:list [--tag-type topic]
laravel tags:create "Laravel Rust" [--tag-type topic]
laravel tags:delete laravel-rust [--tag-type topic]
```

## Config

| Setting | Env | Default |
|---|---|---|
| `default_type` | `TAGS_DEFAULT_TYPE` | `""` (untyped) |
