# rupirate-markdown

Markdown → HTML rendering for Laravel Rust. A port of `spatie/laravel-markdown`.

## Install

```toml
[dependencies]
rupirate-markdown = { path = "../rupirate/rupirate-markdown" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_markdown::MarkdownServiceProvider);
})
```

## Usage

Inject `Markdown` wherever it is needed, or use the free function:

```rust
use rupirate_markdown::{Markdown, to_html};

let html = to_html("# Hello\n\nSome *text*.");

let markdown = Markdown::new();
let html = markdown.to_html("# Hello");
```

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `MARKDOWN_TABLES` | `true` | GitHub-flavored tables |
| `MARKDOWN_STRIKETHROUGH` | `true` | `~~strikethrough~~` |
| `MARKDOWN_TASKLISTS` | `true` | `- [ ]` / `- [x]` task lists |
| `MARKDOWN_FOOTNOTES` | `false` | `[^1]` footnotes |
| `MARKDOWN_SMART_PUNCTUATION` | `false` | Smart quotes, dashes, ellipses |
