# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `TagService`: attach/detach/sync by name, `with_any_tags` /
  `with_all_tags` scopes, typed tags, slug normalization.
- `HasTags` trait for any model (taggable by (type, id) pair).
- `TagStore` trait with an in-memory store (default) and a
  database-backed store (`DbTagStore`) over the `tags` / `taggables`
  tables; `Tag` `#[model]` and forward-only migrations included.
- `tags:list` / `tags:create` / `tags:delete` commands.
