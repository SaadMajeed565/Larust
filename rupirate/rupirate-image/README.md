# rupirate-image

Image manipulation for Laravel Rust, in the shape of Intervention Image:
read an image, chain operations on it, encode it. Pure processing — no
routes, no database, no HTTP.

## Install

```toml
[dependencies]
rupirate-image = { path = "../rupirate/rupirate-image" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_image::ImageServiceProvider);
})
```

The provider registers an `ImageManager` singleton. You can also use
`Image` directly with no setup at all.

## Usage

```rust
use rupirate_image::{Format, Image, Position};

// Fluent, by value — every operation returns the image.
let bytes = Image::open("photo.jpg")?
    .resize(800, 600)          // fit inside the box, aspect kept
    .grayscale()
    .encode(Format::Jpeg { quality: 85 })?;
```

Or through the manager, which applies the app's configured defaults:

```rust
use laravel::container::Inject;
use rupirate_image::ImageManager;

let manager: Inject<ImageManager> = ...;
let thumbnail = manager.read(bytes)?.thumbnail(400, 400);
let png = manager.encode(&thumbnail, None)?; // None = configured default format
```

## Operations

| Method | What it does |
|---|---|
| `read(bytes)` / `open(path)` / `new(w, h)` / `solid(w, h, rgb)` | Create an image |
| `resize(w, h)` | Fit inside the box, aspect kept |
| `resize_exact(w, h)` | Stretch to exactly the size |
| `cover(w, h)` | Fill the box, crop the centre (no letterbox) |
| `scale(factor)` | Scale by a factor (`0.5` halves) |
| `thumbnail(w, h)` | Like `resize`, never enlarges |
| `crop(x, y, w, h)` | Crop; clamped to the image, never panics |
| `rotate90` / `rotate180` / `rotate270` | Rotate |
| `flip_horizontal` / `flip_vertical` | Mirror |
| `grayscale` / `invert` | Colour |
| `blur(sigma)` / `sharpen(sigma, threshold)` | Focus |
| `brightness(value)` / `contrast(value)` | Tone |
| `watermark(mark, position, opacity)` | Overlay another image |
| `encode(format)` / `save(path)` | Write out (format from extension on `save`) |

`watermark` takes a `Position` (`TopLeft`, `TopRight`, `BottomLeft`,
`BottomRight`, `Center`, 10px from the edges) and an opacity from 0.0 to
1.0; a watermark larger than the image is scaled down to fit first.

Formats: `Format::Png`, `Format::Jpeg { quality }`, `Format::Gif`,
`Format::WebP`, `Format::Bmp`. `Format::from_name("jpg")` and
`Format::from_path("photo.jpeg")` parse them; JPEG quality defaults to
90 unless you say otherwise.

## Configuration

| Env var | Default | What it does |
|---|---|---|
| `IMAGE_DEFAULT_FORMAT` | `png` | Format `ImageManager::encode` uses when none is given |
| `IMAGE_JPEG_QUALITY` | `90` | JPEG quality (1–100) for that default |

## Notes

- Built on the `image` crate (0.25). Errors are `image::ImageError`,
  not framework errors — the whole editing API is framework-free and
  works outside an app.
- Resizing uses Lanczos3 resampling.
- `save` infers the format from the file extension and fails on an
  unknown one.
- Doctests need a real temp dir: `/tmp` here is a 512M tmpfs and the
  doctest link overflows it — run them with
  `TMPDIR=$PWD/target/tmpdir cargo test -p rupirate-image --doc`.
