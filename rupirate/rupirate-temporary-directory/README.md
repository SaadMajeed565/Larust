# rupirate-temporary-directory

Managed temporary directories with automatic cleanup.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-temporary-directory = { path = "../rupirate/rupirate-temporary-directory" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_temporary_directory::TemporaryDirectory;

let dir = TemporaryDirectory::new().unwrap();
let file = dir.path().join("notes.txt");
std::fs::write(&file, "hello").unwrap();
assert!(file.exists());
// `dir` is deleted automatically when it goes out of scope.
```

See the crate documentation (`cargo doc --open -p rupirate-temporary-directory`) and the
integration tests under `tests/` for more.

## License

MIT
