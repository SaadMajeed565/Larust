# rupirate-og-image

Open Graph images for Laravel Rust — render 1200×630 social-share images
with a title and subtitle, Spatie `spatie/laravel-og-image` style, rebuilt
in Rust.

## Install

```toml
[dependencies]
rupirate-og-image = { path = "../rupirate/rupirate-og-image" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


Register the provider in `src/app.rs`:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_og_image::OgImageServiceProvider);
})
```

## Usage

```rust
use rupirate_og_image::OgImage;

// PNG bytes (needs a TrueType font — see below)
let png = OgImage::new()
    .title("How Counting Started")
    .subtitle("A story in six minutes")
    .background("#1a1a2e")
    .render_png()?;

// SVG text — always available, needs no font
let svg = OgImage::new().title("Hello").to_svg()?;

// Write to disk (.svg writes SVG, anything else writes PNG)
OgImage::new().title("Hello").save("storage/app/og-images/hello.png")?;
```

From a handler, inject the configured service:

```rust
use laravel::container::Inject;
use rupirate_og_image::OgImage;

async fn og(og: Inject<OgImage>) -> laravel::http::Response {
    let png = og.clone().title("My Post").render_png().unwrap();
    laravel::http::Response::new(png)
}
```

Or generate from the console:

```bash
laravel og-image:generate "How Counting Started" --subtitle "A story in six minutes" --output og.png
laravel og-image:generate "Hello" --svg --output og.svg
laravel og-image:generate "Hello" --background "#0f766e"
```

## Fonts (PNG rendering)

PNG rendering needs a TrueType font. By default the package looks for
DejaVu Sans / Liberation Sans / Noto Sans in the usual system locations
(Linux, macOS, Windows). Point it elsewhere with config or the builder:

```rust
OgImage::new().font("/path/to/MyFont-Bold.ttf")
```

## Config

All knobs live in the `OgImageConfig` section (`OG_IMAGE_*` env vars):

| Setting | Env | Default |
|---|---|---|
| `width` | `OG_IMAGE_WIDTH` | `1200` |
| `height` | `OG_IMAGE_HEIGHT` | `630` |
| `background` | `OG_IMAGE_BACKGROUND` | `#1a1a2e` |
| `title_color` | `OG_IMAGE_TITLE_COLOR` | `#ffffff` |
| `subtitle_color` | `OG_IMAGE_SUBTITLE_COLOR` | `#e0e0e0` |
| `font_path` | `OG_IMAGE_FONT_PATH` | auto-detect |
| `title_size` | `OG_IMAGE_TITLE_SIZE` | `72` |
| `subtitle_size` | `OG_IMAGE_SUBTITLE_SIZE` | `36` |
| `format` | `OG_IMAGE_FORMAT` | `png` |
