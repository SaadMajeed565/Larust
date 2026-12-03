# rupirate-feed

RSS, Atom, and JSON feeds, for Laravel Rust.
A port of `spatie/laravel-feed`.

## Install

```toml
[dependencies]
rupirate-feed = "0.1"
```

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
