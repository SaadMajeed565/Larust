# rupirate-simple-excel

Simple spreadsheet read/write: CSV and basic XLSX.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-simple-excel = { path = "../rupirate/rupirate-simple-excel" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_simple_excel::SimpleExcel;

let rows = vec![
    vec!["name".to_string(), "age".to_string()],
    vec!["Ada".to_string(), "36".to_string()],
];
SimpleExcel::write_csv("/tmp/people.csv", &rows).unwrap();
let back = SimpleExcel::read_csv("/tmp/people.csv").unwrap();
assert_eq!(back.rows, rows);
```

See the crate documentation (`cargo doc --open -p rupirate-simple-excel`) and the
integration tests under `tests/` for more.

## License

MIT
