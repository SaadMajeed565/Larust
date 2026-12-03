# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- OpenAPI 3.1 document generation from the application's route table
  (`Application::routes()`), with path parameters, optional-parameter
  expansion, `ANY` expansion, and configurable excludes.
- `Operation` metadata registry on the `Scramble` service, with
  `schemars`-derived request/response schemas hoisted into
  `components.schemas`.
- `scramble:export` command, with `--output` and `--ui` (Scalar docs page).
- `Scramble::document(&app)` / `document_from(&RouteTable)` helpers.
- Known limitation: no live `GET /docs/api.json` route — Laravel Rust
  0.1.4 does not expose the route table to request handlers.
