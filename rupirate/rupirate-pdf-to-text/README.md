# rupirate-pdf-to-text

Extract plain text from PDF files.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-pdf-to-text = { path = "../rupirate/rupirate-pdf-to-text" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_pdf_to_text::Pdf;

// let pdf = Pdf::from_path("document.pdf").unwrap();
// println!("{}", pdf.text().unwrap());
```

Needs a real PDF file — the commented-out lines are the real call.

See the crate documentation (`cargo doc --open -p rupirate-pdf-to-text`) and the
integration tests under `tests/` for more.

## License

MIT
