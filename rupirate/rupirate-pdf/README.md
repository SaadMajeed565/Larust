# rupirate-pdf

PDF from HTML or a URL via a headless browser, for Laravel Rust —
Browsershot-style fluent API, Spatie `spatie/laravel-pdf` style.

## Install

```toml
[dependencies]
rupirate-pdf = { path = "../rupirate/rupirate-pdf" }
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
    providers.add(rupirate_pdf::PdfServiceProvider);
})
```

You also need a headless Chromium/Chrome binary. Set its path with
`PDF_CHROME_PATH` (default `chromium`, i.e. whatever is on `PATH`).

## Usage

```rust
use laravel::container::Inject;
use rupirate_pdf::PdfRenderer;

async fn invoice(renderer: Inject<PdfRenderer>) -> laravel::Result<Vec<u8>> {
    let bytes = renderer
        .html("<h1>Invoice #42</h1>")
        .paper_size("A4")
        .bytes()
        .await?;
    Ok(bytes)
}

// From a URL, straight to disk:
renderer
    .url("https://example.com/report")
    .save("storage/app/report.pdf")
    .await?;
```

Without the framework:

```rust
use rupirate_pdf::Pdf;

let bytes = Pdf::from_html("<h1>Hello</h1>").bytes().await?;
Pdf::from_url("https://example.com").save("out.pdf").await?;
```

From the console:

```bash
laravel pdf:make https://example.com --output report.pdf
laravel pdf:make "<h1>Hello</h1>" --html --output hello.pdf --paper-size Letter --landscape
```

## Builder API

| Method | Notes |
|---|---|
| `html(..)` / `url(..)` | Source to render |
| `paper_size("A4")` | A3, A4, A5, Legal, Letter, Tabloid |
| `landscape(true)` | Landscape orientation |
| `margins(Margins::all(10.0))` | Millimetres |
| `header_html(..)` / `footer_html(..)` | Repeated on every page |
| `scale(0.9)` | Page scale |
| `timeout_secs(60)` | Kill the render after N seconds |
| `chrome_path(..)` | Browser binary override |

## CLI limitation (honest note)

Rendering shells out to `chrome --headless --print-to-pdf`. The plain
Chrome CLI cannot express paper size, margins, landscape, or custom
header/footer HTML — it uses Chrome's own defaults for those. The builder
records them anyway, and `Pdf::unsupported_options()` lists exactly which
options a render would drop, so nothing is silently ignored. A future
CDP-based renderer can apply them.

## Config

| Setting | Env | Default |
|---|---|---|
| `chrome_path` | `PDF_CHROME_PATH` | `chromium` |
| `paper_size` | `PDF_PAPER_SIZE` | `A4` |
| `landscape` | `PDF_LANDSCAPE` | `false` |
| `timeout_secs` | `PDF_TIMEOUT_SECS` | `30` |
| `virtual_time_budget_ms` | `PDF_VIRTUAL_TIME_BUDGET_MS` | `5000` |
