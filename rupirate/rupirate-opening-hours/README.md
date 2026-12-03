# rupirate-opening-hours

Business opening-hours logic: is it open now, when does it open next.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-opening-hours = { path = "../rupirate/rupirate-opening-hours" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use chrono::{NaiveDate, NaiveTime};
use rupirate_opening_hours::OpeningHours;

let hours = OpeningHours::builder()
    .monday("09:00-12:00").unwrap()
    .tuesday("09:00-17:00").unwrap()
    .build();

let monday_10am = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
    .and_time(NaiveTime::from_hms_opt(10, 0, 0).unwrap());
assert!(hours.is_open_at(monday_10am));

let monday_noon = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
    .and_time(NaiveTime::from_hms_opt(12, 30, 0).unwrap());
assert!(!hours.is_open_at(monday_noon));
```

See the crate documentation (`cargo doc --open -p rupirate-opening-hours`) and the
integration tests under `tests/` for more.

## License

MIT
