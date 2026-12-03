# rupirate-medialibrary

Attach files and image conversions to any model, for Laravel Rust.
A port of `spatie/laravel-medialibrary`.

## Install

```toml
[dependencies]
rupirate-medialibrary = { path = "../rupirate/rupirate-medialibrary" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_medialibrary::MediaLibraryServiceProvider);
})
```

Run migrations (`laravel migrate`) to create the `media` table.

## Usage

```rust
use laravel::container::Inject;
use rupirate_medialibrary::MediaLibrary;

let library = app.resolve::<MediaLibrary>().await;

// Attach a file to a model (model type + id, collection, name, file name, bytes, mime).
let media = library
    .add_media("post", post.id, "images", "hero", "hero.jpg", &bytes, Some("image/jpeg"))
    .await?;

// Images get `thumb` (150x150) and `preview` (800x800) conversions.
let url = library.url(&media, Some("thumb")); // /storage/media/1/conversions/thumb-hero.jpg
let original = library.url(&media, None);

let images = library.media_for("post", post.id, "images").await?;
let first = library.first_media("post", post.id, "images").await?;
let bytes = library.read(&media, Some("thumb"))?;
library.delete_media(media.id).await?;
```

Custom conversions:

```rust
use rupirate_medialibrary::Conversion;
let library = MediaLibrary::new(&config)
    .with_conversions(vec![Conversion::new("card", 600, 400)]);
```

## Commands

- `media:regenerate` — re-generate conversions for every stored image.
- `media:clear` — delete every media row and file.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `MEDIA_DISK_ROOT` | `storage/app/media` | Directory files are stored under |
| `MEDIA_URL_PREFIX` | `/storage/media` | URL prefix files are served from |
| `MEDIA_DISK` | `local` | Disk name recorded on each row |

Files live under `<disk root>/<media id>/`, conversions under
`<disk root>/<media id>/conversions/`. Serve `disk_root` at
`url_prefix` from your app (e.g. via the `public` disk) or add your own
route that calls `library.read(...)`.
