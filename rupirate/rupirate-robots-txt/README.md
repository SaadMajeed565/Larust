# rupirate-robots-txt

Parse and generate robots.txt files.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/rupirate) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-robots-txt = { path = "../rupirate/rupirate-robots-txt" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/rupirate> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form).


## Usage

```rust
use rupirate_robots_txt::RobotsTxt;

let robots = RobotsTxt::parse("User-agent: *\nDisallow: /private/\n");
assert!(!robots.is_allowed("*", "/private/file.html"));
assert!(robots.is_allowed("*", "/public/file.html"));
```

See the crate documentation (`cargo doc --open -p rupirate-robots-txt`) and the
integration tests under `tests/` for more.

## License

MIT
