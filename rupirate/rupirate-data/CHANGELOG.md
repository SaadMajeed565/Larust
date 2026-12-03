# Changelog

## 0.1.0 — 2026-12-02

- `Data` trait: serde-based `from_json` / `from_value` / `to_json` /
  `to_value` plus `validate` against the type's own `rules()`.
- `Rule` / `Rules` / `Validator` / `ValidationErrors`: Laravel's rule
  language (`Required`, `Nullable`, types, lengths, bounds, `Email`,
  `Url`, `In`, `Regex`, custom closures), dot-path fields, Laravel-style
  messages.
- `DataCollection`: typed lists with `to_json`, `map`, `filter`, and
  `validate_all` with `items.{index}.{field}` error paths.
- `Transform`: `only` / `except` / `rename` output reshaping.
- `DataService` + `DataServiceProvider`: decode with optional
  `DATA_VALIDATE_ON_DECODE` strictness, plus validate/transform
  helpers; `DataError` for JSON vs validation failures.
