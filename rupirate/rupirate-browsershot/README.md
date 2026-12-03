# rupirate-browsershot

Headless-Chrome screenshots and PDFs via the Chrome CLI.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-browsershot = { path = "../rupirate/rupirate-browsershot" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_browsershot::Browsershot;

let shot = Browsershot::url("https://example.com")
    .window_size(1280, 800)
    .chrome_binary("google-chrome");
// let path = shot.screenshot("example.png").unwrap();
```

The capture itself needs a headless Chrome/Chromium binary — the commented-out `screenshot(...)` line is the real call; the builder setup above it runs without Chrome.

See the crate documentation (`cargo doc --open -p rupirate-browsershot`) and the
integration tests under `tests/` for more.

## License

MIT
