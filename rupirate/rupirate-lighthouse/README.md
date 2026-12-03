# rupirate-lighthouse

Run Google Lighthouse via its CLI and parse the JSON report.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-lighthouse = { path = "../rupirate/rupirate-lighthouse" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_lighthouse::Lighthouse;

let lighthouse = Lighthouse::new()
    .url("https://example.com")
    .lighthouse_binary("lighthouse");
// let report = lighthouse.run().unwrap();
// println!("performance: {:?}", report.performance);
```

The commented-out `run()` line is the real call — it needs the `lighthouse` CLI and network access.

See the crate documentation (`cargo doc --open -p rupirate-lighthouse`) and the
integration tests under `tests/` for more.

## License

MIT
