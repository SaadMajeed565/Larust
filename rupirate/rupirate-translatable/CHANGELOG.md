# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `Translations` (one field) and `TranslatableFields` (all fields of
  a model): locale → text maps with the fallback chain (requested →
  fallback → first available), usable directly as `#[model]` JSON
  column types via the `db::Json` derive.
- `HasTranslations` trait for models; `TranslatableService` holding
  the configured default/fallback locales.
- `translatable:locales` command.
