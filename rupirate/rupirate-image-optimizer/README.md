# rupirate-image-optimizer

Optimize images via CLI tools (jpegoptim, pngquant, gifsicle, svgo).

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-image-optimizer = { path = "../rupirate/rupirate-image-optimizer" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_image_optimizer::OptimizerChain;

// Optimize a file in place; tools that are not installed are listed
// in `report.skipped` instead of failing the run.
let result = OptimizerChain::new().optimize("/tmp/photo.jpg");
// let report = result.unwrap();
// println!("optimized: {}, skipped: {:?}", report.optimized, report.skipped);
```

Runs without any optimizer installed: tools that are missing are listed in `report.skipped` instead of failing the run.

See the crate documentation (`cargo doc --open -p rupirate-image-optimizer`) and the
integration tests under `tests/` for more.

## License

MIT
