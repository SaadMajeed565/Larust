# rupirate-url-signer

Signed URLs with HMAC and expiry.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-url-signer = { path = "../rupirate/rupirate-url-signer" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_url_signer::UrlSigner;

let signer = UrlSigner::new("my-secret-key");
let signed = signer.sign("https://example.com/download/report.pdf", 1893456000);
assert!(signer.verify(&signed).is_ok());

let tampered = signed.replace("report.pdf", "other.pdf");
assert!(signer.verify(&tampered).is_err());
```

See the crate documentation (`cargo doc --open -p rupirate-url-signer`) and the
integration tests under `tests/` for more.

## License

MIT
