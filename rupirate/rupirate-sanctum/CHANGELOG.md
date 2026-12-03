# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `Sanctum` service: `create_token` (plaintext shown once, SHA-256 hash
  stored), `find_token` (constant-time secret check, expiry check,
  `last_used_at` refresh), `revoke`, `revoke_all_for`, `prune_expired`,
  `current_token`.
- `SanctumGuard<U>`: a `RequestGuard` for model users, authenticating
  `Authorization: Bearer {id}|{secret}`.
- `CheckAbilities` (all) and `CheckAbility` (any) middleware.
- `sanctum:prune-expired` command.
- `personal_access_tokens` table migration, registered by the provider.
