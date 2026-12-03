# rupirate-db-dumper

Dump MySQL, PostgreSQL and SQLite databases via their CLI tools.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-db-dumper = { path = "../rupirate/rupirate-db-dumper" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_db_dumper::{SqliteDumper, Dumper};

let dumper = SqliteDumper::new("/tmp/example.db")
    .sqlite_binary("sqlite3");
// let sql = dumper.dump_to_string().unwrap();
```

The commented-out `dump_to_string()` line is the real call — it needs the `sqlite3` CLI and a real database file.

See the crate documentation (`cargo doc --open -p rupirate-db-dumper`) and the
integration tests under `tests/` for more.

## License

MIT
