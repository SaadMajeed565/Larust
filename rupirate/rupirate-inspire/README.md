# rupirate-inspire

A tiny example package for Laravel Rust: random inspirational quotes as a
service, route, view and console command. This is the template for all
rupirate packages — copy it to start a new package.

## Install

```toml
[dependencies]
rupirate-inspire = { path = "../rupirate/rupirate-inspire" }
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
    providers.add(rupirate_inspire::InspireServiceProvider);
})
```

## Usage

Visit `GET /inspire` — it renders a random quote in the namespaced
`inspire::quote` view. From the console:

```bash
laravel inspire:list
```

The `Quotes` service on its own, without the framework:

```rust
use rupirate_inspire::Quotes;

let quotes = Quotes::new(true);
assert!(!quotes.all().is_empty());
let _quote = quotes.random(); // picked by the current time, so it varies
```

## Config

| Setting | Env | Default |
|---|---|---|
| `header` | `INSPIRE_HEADER` | `true` |

When `header` is true the page shows the "Inspire" heading above the quote.

## License

MIT
