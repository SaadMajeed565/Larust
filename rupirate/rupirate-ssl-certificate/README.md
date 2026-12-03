# rupirate-ssl-certificate

Fetch and validate SSL certificates for a host.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-ssl-certificate = { path = "../rupirate/rupirate-ssl-certificate" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_ssl_certificate::SslCertificate;

// let cert = SslCertificate::for_host("example.com").unwrap();
// assert!(cert.is_valid());
// println!("expires in {} days", cert.days_until_expiry());
```

Needs network access to fetch the live certificate — the commented-out lines are the real call.

See the crate documentation (`cargo doc --open -p rupirate-ssl-certificate`) and the
integration tests under `tests/` for more.

## License

MIT
