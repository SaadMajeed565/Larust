# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `Dompdf` factory (registered as a singleton) + `Document` builder:
  `load_html`, `load_view` (MiniJinja), `set_paper` / `set_paper_by_name`
  (`a4`, `letter`, `legal`, `a5`, `a3`; portrait/landscape),
  `render` to PDF bytes, `save`, `download`, `stream`, `warnings`.
- Rendering via printpdf 0.8's HTML engine — no browser, no Chrome.
