# Changelog

## 0.1.1 — 2026-12-04

- Docs only, no code changed. The README now shows the path dependency
  without the `/rupirate/` folder (`rupirate-sanctum = { path = "../rupirate-sanctum" }`),
  the testbed mention is removed, and the install section now walks
  through the full migration detail plus a Commands section
  (`laravel sanctum:prune-expired`).

## 0.1.0 — 2026-12-04

First release.

- `Sanctum` service: `create_token` (plaintext shown once, SHA-256 hash
  stored), `find_token` (constant-time secret check, expiry check,
  `last_used_at` refresh), `revoke`, `revoke_all_for`, `prune_expired`,
  `current_token`.
- `SanctumGuard<U>`: a `RequestGuard` for model users, authenticating
  `Authorization: Bearer {id}|{secret}`.
- `CheckAbilities` (all) and `CheckAbility` (any) middleware.
- `sanctum:prune-expired` command.
- `personal_access_tokens` table migration, registered by the provider.

A hostile audit (21 findings: 0 Critical, 1 High, 5 Medium, 15 Low)
and a red-team re-attack. All 21 fixed; see `SANCTUM-AUDIT.md` and
`SANCTUM-COMPLETION-REPORT.md` at the workspace root.

### Security

- **Guard checks the token's user type (R-H1, High).** A token minted
  for one user model no longer authenticates as another model with
  the same id. Strict by default, no opt-out.
- **`CheckAbilities::new([])` denies (R-M1).** An empty ability list
  used to let every authenticated token through (vacuous truth in
  `can_all`); it now denies, and `can_all(&[])` is false.
- **Audit logging (A-M1).** Token creation, auth success (debug),
  auth failure (warn, with id and reason), cross-type rejection
  (warn), revocation and pruning (info), through the `log` facade.
  No line ever carries a token or secret value.
- **Bearer input is capped (R-L6).** Tokens over 256 characters are
  rejected before hashing or hitting the database.
- **Expiry arithmetic is checked (A-L2).** An absurd
  `SANCTUM_EXPIRATION` fails `create_token` with an error, never a
  panic.

### Added

- `list_tokens_for` — a user's tokens, oldest first (hash only).
- `revoke_for_user` — revoke one of a user's tokens by id, scoped
  to that user.
- `revoke_all_for_type` — revoke by stored type name + id, the
  escape hatch for tokens orphaned by a model move or a deleted user.
- `SANCTUM_REFRESH_LAST_USED_AT` config (default `true`). Off, a
  successful authentication stops writing `last_used_at` (R-L7).
- Indexes: composite on `(tokenable_type, tokenable_id)` and one on
  `expires_at` (new migration `2026_12_04_000001`) (A-M3).
- `current_token()` re-checks expiry on every call (R-L1).
- `create_token` validates inputs: name max 255 chars, at most 100
  abilities, each max 255 chars and never empty (A-L1).
- Corrupt abilities JSON logs a warning and yields no abilities
  (A-L3). The stored hash is skipped by serde, so it cannot leak
  into a JSON response (R-L10).
- All five doc examples now compile (`no_run` instead of `ignore`)
  (A-M4).

### Production-ready fixes

- **Compiles standalone.** `laravel-rust` now declares the
  `database-sqlite` feature in its real dependencies, so the crate
  checks and publishes on its own. Before this, it only enabled the
  `database` feature and failed to compile outside the test suite
  with 57 errors in the framework's database crate.
- **Standalone publishing.** Version `0.1.0`, edition `2021`, and
  license `MIT` are set explicitly in this crate's `Cargo.toml`,
  with an explicit `include` list, so it publishes on its own with
  `cargo publish`.
- **Long-form guide.** `DOCUMENTATION.md` is a complete step-by-step
  guide: install, quickstart, tokens, routes, abilities, expiry,
  revocation, pruning, config, how it works, security, production
  checklist, troubleshooting, reference. The README points at it.

### Design decisions (defaults the application can override)

- Guard type check is strict, no opt-out (Q1).
- Empty ability list denies (Q2).
- Never-expire default stays `0` (upstream Laravel parity) (Q3).
- Audit logging uses the `log` facade (Q4).
- `current_token()` re-checks expiry (Q5).
- Index additions ship as a new migration; the framework is
  forward-only, so there is no down migration (Q6).
- Orphaned tokens are the application's job (`revoke_all_for`
  before deleting a user) plus the `revoke_all_for_type` escape
  hatch (Q7).
- The SHA-256 hash format was deliberately not changed: the secret
  is a 40-character CSPRNG value (~238 bits), so offline brute
  force is infeasible, and a slow hash would be a breaking schema
  change with no gain (R-L2).
- No token binding (DPoP/mTLS) and no in-crate rate limiting: the
  crate has no routes of its own, so throttling belongs to the app's
  routes (R-L3, R-L4). Token-id existence stays timing-observable;
  knowing an id is useless without the secret (R-L5).
