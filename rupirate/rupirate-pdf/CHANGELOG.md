# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `PdfRenderer` service + fluent `Pdf` builder: HTML/URL source, paper size,
  landscape, margins, header/footer HTML, scale, timeout.
- CLI renderer over headless Chrome (`--headless --print-to-pdf`) with
  clear errors when the browser is missing or the render times out.
- `Pdf::unsupported_options()` lists the options the Chrome CLI cannot
  express (paper size, margins, landscape, header/footer, scale).
- `pdf:make` console command.
- Note: no usable headless browser was present in the build environment
  (the only Chrome is a policy-locked managed build), so live rendering
  is untested there; all non-browser behavior is covered by tests.
