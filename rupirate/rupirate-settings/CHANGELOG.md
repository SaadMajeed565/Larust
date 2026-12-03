# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- Typed key-value settings (`get` / `get_or` / `set` / `set_many` /
  `has` / `forget` / `forget_with_prefix` / `all` / `all_with_prefix`)
  over any serializable type, stored as JSON.
- Database-backed store with a shipped `settings` migration, plus an
  in-memory store (`SETTINGS_DRIVER=memory`).
- In-memory cache, kept fresh by writes, clearable with `clear_cache`.
- Dotted-path key validation.
- Console commands: `settings:list`, `settings:get`, `settings:set`,
  `settings:forget`.
