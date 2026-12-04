# rupirate-holidays

Holiday calendars: country and year to holiday dates.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/rupirate) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-holidays = { path = "../rupirate/rupirate-holidays" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/rupirate> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form).


## Usage

```rust
use rupirate_holidays::Holidays;

let us_2026 = Holidays::for_country("US", 2026);
assert!(us_2026.iter().any(|h| h.name == "Christmas Day"));

let christmas = us_2026.iter().find(|h| h.name == "Christmas Day").unwrap();
assert_eq!(christmas.date.to_string(), "2026-12-25");
```

See the crate documentation (`cargo doc --open -p rupirate-holidays`) and the
integration tests under `tests/` for more.

## License

MIT
