# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `OgImage` builder: title, subtitle, background color or image, sizes, font.
- PNG rendering with `ab_glyph` + `image` (system-font auto-detect, DejaVu default).
- SVG rendering (no font needed).
- `OgImageConfig` section with `OG_IMAGE_*` env defaults.
- `og-image:generate` console command (`--subtitle`, `--output`, `--background`, `--svg`).
