# rupirate-markdown

Markdown → HTML rendering for Laravel Rust. A port of `spatie/laravel-markdown`.

## Install

```toml
[dependencies]
rupirate-markdown = "0.1"
```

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
