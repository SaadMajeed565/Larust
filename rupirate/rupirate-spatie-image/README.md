# rupirate-spatie-image

Image manipulation with a Spatie-style fluent API.

A framework-agnostic plain Rust library in the
[rupirate](https://github.com/SaadMajeed565/Larust) workspace — no Laravel Rust dependency,
no service provider, no config. Depend on it from any Rust app.

## Install

```toml
[dependencies]
rupirate-spatie-image = { path = "../rupirate/rupirate-spatie-image" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


## Usage

```rust
use rupirate_spatie_image::Image;

// let image = Image::load("photo.jpg").unwrap()
//     .resize(800, 600)
//     .grayscale()
//     .blur(1.5);
// image.save("photo-small.jpg").unwrap();
```

Needs a real image file — the commented-out lines are the real call.

See the crate documentation (`cargo doc --open -p rupirate-spatie-image`) and the
integration tests under `tests/` for more.

## License

MIT
