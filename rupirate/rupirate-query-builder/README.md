# rupirate-query-builder

API filtering, sorting, includes and pagination over collections, Spatie
`spatie/laravel-query-builder` style, for Laravel Rust.

## Install

```toml
[dependencies]
rupirate-query-builder = { path = "../rupirate/rupirate-query-builder" }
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
    providers.add(rupirate_query_builder::QueryBuilderServiceProvider);
})
```

## Usage

In a handler, inject the service and build over a collection (e.g. models
loaded from the database):

```rust
use laravel::container::Inject;
use laravel::http::{Json, Request};
use rupirate_query_builder::{AllowedFilter, AllowedSort, QueryBuilderService};

async fn index(request: Request, qb: Inject<QueryBuilderService>) -> Json<Page<Post>> {
    let params = qb.from_request(&request);
    let page = qb
        .builder(Post::query().get().await?)
        .allowed_filters([
            AllowedFilter::exact("title", |p: &Post| p.title.as_str()),
            AllowedFilter::partial("q", |p: &Post| p.title.as_str()),
            AllowedFilter::custom("votes", |p: &Post, v: &FilterValue| {
                // handle filter[votes][gt]=10 etc.
            }),
        ])
        .allowed_sorts([
            AllowedSort::by_key("id", |p: &Post| p.id),
            AllowedSort::by_key("votes", |p: &Post| p.votes),
        ])
        .allowed_includes(["author"])
        .paginate(&params);
    Json(page)
}
```

Without the framework:

```rust
use rupirate_query_builder::{AllowedFilter, QueryBuilder, QueryParams};

let params = QueryParams::from_query_str("filter[name]=taylor&sort=-id&page[size]=10");
let page = QueryBuilder::new(posts)
    .allowed_filters([AllowedFilter::exact("name", |p: &Post| p.name.as_str())])
    .paginate(&params);
```

## Query string API

| Param | Example |
|---|---|
| `filter[field]=value` | `filter[title]=Hello` (exact) |
| `filter[field][op]=value` | `filter[votes][gt]=10` (`eq`, `ne`, `gt`, `ge`, `lt`, `le`, `like`, `in`, `not_in`) |
| `filter[field]=a,b` | matches any of the values |
| `sort=field,-other` | ascending, `-` prefix = descending; first sort wins |
| `page[number]=2&page[size]=10` | pagination (size clamped to the configured max) |
| `include=author,comments` | requested includes (only allowed ones are reported) |
| `fields[posts]=title,body` | sparse fieldsets (parsed, for the handler to apply) |

Unknown filters and sorts are ignored (a documented deviation from the
PHP package, which throws — public APIs should not 500 on a typo'd
query param).

## Config

| Setting | Env | Default |
|---|---|---|
| `default_page_size` | `QUERY_BUILDER_DEFAULT_PAGE_SIZE` | `15` |
| `max_page_size` | `QUERY_BUILDER_MAX_PAGE_SIZE` | `100` |
