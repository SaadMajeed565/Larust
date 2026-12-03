# Changelog

## 0.1.0 — 2026-12-02

- `Image`: Intervention-style fluent API — `read` / `open` / `new` /
  `solid`, `resize` / `resize_exact` / `cover` / `scale` / `thumbnail`,
  `crop` (clamped), `rotate90/180/270`, `flip_horizontal/vertical`,
  `grayscale`, `invert`, `blur`, `sharpen`, `brightness`, `contrast`,
  `watermark` (position + opacity), `encode` / `save`.
- `Format`: PNG, JPEG (quality), GIF, WebP, BMP, parsed from names and
  file paths.
- `ImageManager` service + `ImageServiceProvider`: configured default
  format and JPEG quality (`IMAGE_DEFAULT_FORMAT`, `IMAGE_JPEG_QUALITY`).
