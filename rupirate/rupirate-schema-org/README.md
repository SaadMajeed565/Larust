# rupirate-schema-org

Schema.org structured-data builders producing JSON-LD.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-schema-org = { path = "../rupirate/rupirate-schema-org" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_schema_org::{Article, Organization};

let article = Article::new("How Counting Started")
    .author(Organization::new("Panda Studio"))
    .headline("How Counting Started")
    .date_published("2026-11-14");

let json = article.to_json_ld();
assert!(json.contains("\"@type\":\"Article\""));
assert!(json.contains("How Counting Started"));
```

See the crate documentation (`cargo doc --open -p rupirate-schema-org`) and the
integration tests under `tests/` for more.

## License

MIT
