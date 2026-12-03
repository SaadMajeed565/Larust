# rupirate-period

Date periods and intervals: overlap, contains, boundaries.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-period = { path = "../rupirate/rupirate-period" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use chrono::{TimeZone, Utc};
use rupirate_period::Period;

let jan = Period::new(
    Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
    Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap(),
).unwrap();
let mid_jan = Period::new(
    Utc.with_ymd_and_hms(2026, 1, 15, 0, 0, 0).unwrap(),
    Utc.with_ymd_and_hms(2026, 1, 20, 0, 0, 0).unwrap(),
).unwrap();
assert!(jan.contains_period(&mid_jan));
assert!(jan.overlaps(&mid_jan));
```

See the crate documentation (`cargo doc --open -p rupirate-period`) and the
integration tests under `tests/` for more.

## License

MIT
