# rupirate-calendar-links

Generate Google, Outlook and Yahoo calendar links from an event.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-calendar-links = { path = "../rupirate/rupirate-calendar-links" }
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
use rupirate_calendar_links::Event;

let event = Event::new("Team lunch")
    .start(Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap())
    .end(Utc.with_ymd_and_hms(2026, 12, 10, 13, 0, 0).unwrap())
    .description("Weekly team lunch")
    .location("Main office");

let google = event.google().unwrap();
assert!(google.starts_with("https://calendar.google.com/calendar/render?action=TEMPLATE"));
```

See the crate documentation (`cargo doc --open -p rupirate-calendar-links`) and the
integration tests under `tests/` for more.

## License

MIT
