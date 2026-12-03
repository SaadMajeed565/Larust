# rupirate-feed

RSS, Atom, and JSON feeds, for Laravel Rust.
A port of `spatie/laravel-feed`.

## Install

```toml
[dependencies]
rupirate-feed = { path = "../rupirate/rupirate-feed" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_feed::FeedServiceProvider);
})
```

## Usage

Register feeds, then they are served at `GET /feed/{name}` (RSS by
default, `?format=atom` or `?format=json`):

```rust
use rupirate_feed::{Feed, FeedItem, FeedRegistry};

app.resolve::<FeedRegistry>().await.register("blog", || {
    Feed::new("My Blog", "Posts & news", "https://example.com").item(
        FeedItem::new(post.id.to_string(), post.title, post.url)
            .summary(post.excerpt)
            .content(post.body_html)
            .author(post.author_name)
            .updated(post.updated_at)
            .published(post.published_at),
    )
});
```

Or build and render a feed directly, without the route:

```rust
let feed = Feed::new("My Blog", "Posts", "https://example.com")
    .item(FeedItem::new("1", "Hello", "https://example.com/hello"));

let rss = feed.to_rss();     // RSS 2.0
let atom = feed.to_atom();   // Atom 1.0
let json = feed.to_json();   // JSON Feed 1.1
let (body, media_type) = feed.render(FeedFormat::Atom);
```
