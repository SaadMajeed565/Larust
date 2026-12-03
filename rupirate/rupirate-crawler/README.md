# rupirate-crawler

A small web crawler: fetch pages, follow links, observe responses.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-crawler = { path = "../rupirate-crawler" }
```

## Usage

See the crate documentation (`cargo doc --open -p rupirate-crawler`) and the
integration tests under `tests/`.

## License

MIT
