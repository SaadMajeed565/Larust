# rupirate-dompdf

PDFs from HTML for Laravel Rust, in the spirit of
[barryvdh/laravel-dompdf](https://github.com/barryvdh/laravel-dompdf)
for Laravel PHP.

Rendering uses [printpdf](https://crates.io/crates/printpdf)'s HTML
engine (kuchiki + fontconfig), so PDFs render with **no browser and no
Chrome** — the difference from Spatie's PDF package, which drives
headless Chrome.

## Install

```toml
[dependencies]
rupirate-dompdf = { path = "../rupirate/rupirate-dompdf" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_dompdf::DompdfServiceProvider);
})
```

## Usage

Render HTML to PDF bytes:

```rust
use rupirate_dompdf::{Dompdf, Orientation, PaperSize};

let pdf = app.resolve::<Dompdf>().await;
let mut document = pdf.load_html("<h1>Invoice</h1><p>Thank you for your order.</p>");
let bytes = document.render()?;
```

Render a MiniJinja view, set the paper, and respond with a download:

```rust
let pdf = app.resolve::<Dompdf>().await;
let mut document = pdf.load_view("invoices.show", invoice)?;
document.set_paper(PaperSize::A4, Orientation::Landscape);
return document.download("invoice.pdf");
```

`Dompdf` is a stateless factory — each `load_html` / `load_view` call
returns a fresh `Document`, so two requests never share a document's
state.

Other outputs:

```rust
document.save("invoices/2026-12-02-1.pdf")?;  // write to disk
document.stream("invoice.pdf")?;               // inline, for the browser's PDF viewer
document.warnings();                           // printpdf warnings from the last render
```

Paper sizes: `a4`, `letter`, `legal`, `a5`, `a3`; orientations
`portrait` / `landscape`. `set_paper_by_name("letter", "landscape")`
takes the same names as the config.

## Configuration

| Setting | Env | Default |
| --- | --- | --- |
| Default paper size | `DOMPDF_PAPER` | `a4` |
| Default orientation | `DOMPDF_ORIENTATION` | `portrait` |
| Default font family | `DOMPDF_DEFAULT_FONT` | _(empty — printpdf's default)_ |
| Embed fonts | `DOMPDF_FONT_EMBEDDING` | `true` |

The default font is applied as a `body { font-family: ... }` rule
inserted before any author styles, so a template's own `body`
font-family wins.

## Limitations

- printpdf's HTML engine covers everyday HTML/CSS (headings,
  paragraphs, tables, inline styles). It is not a browser: JavaScript
  does not run, and complex CSS layout (flexbox, grid, absolute
  positioning) renders approximately or not at all. For pixel-perfect
  browser rendering, use the Chrome-based PDF package instead.
- Images are not yet supported: `load_html` passes no images to the
  renderer, so `<img>` tags are skipped (and reported in `warnings()`).
  Remote images need fetching first; a future version will resolve
  them.
- The rendered text uses system fonts resolved through fontconfig, so
  the exact look depends on the fonts installed where the app runs.
