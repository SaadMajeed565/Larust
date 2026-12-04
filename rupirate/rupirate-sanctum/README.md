# rupirate-sanctum

API-token authentication for Laravel Rust, in the spirit of
[laravel/sanctum](https://github.com/laravel/sanctum) for Laravel PHP.

This package is only the gap the framework leaves: Laravel Rust 0.1.4
has session auth and the `RequestGuard` pattern, but no
personal-access-token model. So this crate adds one: tokens with
abilities and expiry, a bearer-token guard, and abilities middleware,
and nothing else. SPA cookie auth is deliberately not built: the
framework's session guard already covers it.

The full guide, with every step walked through, is in
[DOCUMENTATION.md](https://github.com/SaadMajeed565/rupirate/blob/main/rupirate/rupirate-sanctum/DOCUMENTATION.md).
This README is the short version. It gets you running.

## Install

From crates.io:

```toml
[dependencies]
rupirate-sanctum = "0.1.1"
```

Or, from a local checkout of <https://github.com/SaadMajeed565/rupirate>, use the path dependency:

```toml
[dependencies]
rupirate-sanctum = { path = "../rupirate-sanctum" }
```

The path is relative to your app's `Cargo.toml`.

Register the provider:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_sanctum::SanctumServiceProvider);
})
```

Then run `migrate` once. The package ships 2 migration files:
`2026_12_02_000000_create_personal_access_tokens_table.rs`, which
creates the `personal_access_tokens` table, and
`2026_12_04_000001_add_personal_access_token_indexes.rs`, which adds
the indexes the token lookups need, on
`(tokenable_type, tokenable_id)` and on `expires_at`. The table
columns are `id`, `tokenable_type`, `tokenable_id`, `name`, `token`
(unique), `abilities`, `last_used_at`, `expires_at`, `created_at`,
and `updated_at`. The framework's migrations are forward-only, so
there is no down migration.

## Usage

Create a token for a user. The plaintext is shown once and cannot be
recovered later. Only the SHA-256 hash of its secret is stored:

```rust
let sanctum = app.resolve::<Sanctum>().await;
let created = sanctum
    .create_token(&user, "ci-deploy", &["read"], None)
    .await?;
// show created.plain_text_token now, e.g. `1|aB3...` (40 secret chars)
```

Protect API routes with the guard. The guard is per user type, so the
application registers it as a service:

```rust
Application::configure()
    .with_services(|services| {
        services.singleton(|_| async move {
            Ok(SanctumGuard::<User>::new())
        });
    })
    .with_routing(|routing, _| {
        routing.api(|route| {
            route
                .middleware(Authenticate::via::<SanctumGuard<User>>())
                .middleware(CheckAbilities::new(["servers:create"]))
                .group(|route| {
                    route.post("/servers", servers::store);
                });
        });
    })
```

`CheckAbilities` requires every listed ability; `CheckAbility`
requires at least one. A token with `["*"]` grants everything. A
request with no token, or a token missing an ability, gets a `403`;
a request the guard cannot authenticate gets a `401`.

In a handler, the authenticated user is available as an extractor:

```rust
async fn me(user: Authenticated<User>) -> String {
    user.0.email.clone()
}
```

Other operations:

```rust
sanctum.find_token(plain_text_token).await?;  // None when unknown, wrong, or expired
sanctum.revoke(token).await?;                  // revoke one token
sanctum.revoke_all_for(&user).await?;          // revoke all of a user's tokens
sanctum.prune_expired().await?;                // delete expired tokens, returns the count
sanctum.list_tokens_for(&user).await?;         // a user's tokens, oldest first
sanctum.revoke_for_user(&user, token_id).await?; // revoke one of a user's tokens by id
sanctum.revoke_all_for_type("app::models::User", "42").await?; // by stored type + id
```

`list_tokens_for` is how an operator finds the leaked token to
revoke: the rows carry only the stored hash, never the plaintext,
so they are safe to show the user. `revoke_for_user` is scoped to
the user, so it cannot touch another user's token.
`revoke_all_for_type` is the escape hatch for tokens orphaned by a
user-model move or a deleted user (see Security).

## Commands

```console
$ laravel sanctum:prune-expired
```

`sanctum:prune-expired` deletes every expired token and prints how
many were pruned. Run it on a schedule, daily is enough. Tokens
without an expiry are never pruned. The same thing is available in
code as `Sanctum::prune_expired()`.

## Configuration

| Setting | Env | Default |
| --- | --- | --- |
| Token lifetime, in minutes (`0` = never expires) | `SANCTUM_EXPIRATION` | `0` |
| Refresh `last_used_at` on each authentication | `SANCTUM_REFRESH_LAST_USED_AT` | `true` |

Pass an explicit expiry to `create_token` to override the default for
one token. Turn `SANCTUM_REFRESH_LAST_USED_AT` off on read-heavy APIs
or on SQLite: every authentication then stops performing a database
write, so concurrent requests no longer serialize on the token row's
write lock.

## How it works

- A token's plaintext is `{id}|{secret}`. The `personal_access_tokens`
  row stores the SHA-256 hash of the secret, the owning user's type
  and id, a name, abilities as a JSON array, and optional `last_used_at`
  / `expires_at` timestamps. A leaked database never reveals a usable
  token.
- The guard reads the `Authorization: Bearer` token, checks the secret
  against the stored hash in constant time, rejects expired tokens and
  bearer tokens over 256 characters, refreshes `last_used_at` (unless
  `SANCTUM_REFRESH_LAST_USED_AT` is off), verifies the token belongs
  to the guard's user type, loads the user with the model's own query,
  and stashes the token id in the context (`sanctum_token_id`) so the
  abilities middleware and handlers can reload the token with
  `Sanctum::current_token()` (which re-checks expiry on every call).
- Auth events are logged through the `log` facade: token creation,
  successful authentication (debug), failed authentication (warn, with
  the token id and the reason), cross-type guard rejection (warn), and
  revocation and pruning (info). No log line ever carries a token or
  secret value. Retention is the application's logger configuration.

## Security

Design decisions made during hardening. Each is a default the
application can override by changing the behaviour described. None
is hidden configuration.

1. **The guard is strict about the user type.** A token authenticates
   only the user type it was minted for (`tokenable_type` must equal
   the guard's model). A token minted for `User` never authenticates
   as `Admin`, even when both are id 1. There is no opt-out: an app
   relying on cross-type auth was relying on a bug.
2. **An empty ability list denies.** `CheckAbilities::new([])` lets
   nothing through, and `can_all(&[])` is false. `CheckAbility` with
   an empty list also denies. If a route needs no ability check, do
   not attach the middleware at all.
3. **Tokens never expire by default.** `SANCTUM_EXPIRATION` stays `0`
   (upstream Laravel parity). Set it, pass an explicit expiry to
   `create_token`, record token ids at creation, and use
   `list_tokens_for` + `revoke_for_user` to find and revoke a leaked
   token instead of nuking all of the user's tokens.
4. **Audit logging uses the `log` facade.** See "How it works" for
   the events. The crate never logs a token or secret value.
5. **`current_token()` re-checks expiry** on every call. Revocation
   needs no extra check: a revoked token's row is deleted, so the
   lookup returns `None`.
6. **Indexes ship as a new migration.** The framework's migrations
   are forward-only, so there is no down migration.
7. **Orphaned tokens are the application's job.** Call
   `revoke_all_for` before deleting a user. Tokens already orphaned
   (user deleted, or model moved) are cleaned up with
   `revoke_all_for_type` and the stored type name + id.

Other things to know:

- Abilities are exact, case-sensitive strings: `"read"`, `"Read"`,
  and `"read "` are three different abilities, and `"*"` grants
  everything. Never pass user input through as abilities.
  `create_token` caps the name at 255 characters, at most 100
  abilities, each at most 255 characters and never empty.
- A stolen bearer token is fully usable. There is no token binding
  (no DPoP/mTLS). Treat tokens like passwords: set an expiry, watch
  the auth-failure logs, and revoke on suspicion.
- The crate has no routes of its own, so it cannot rate-limit
  authentication. Rate-limit bearer-guarded routes with the
  framework's throttle middleware, and monitor auth failures.
- Put the guard middleware before the abilities middleware. The
  abilities middleware reads the token id the guard stashed; placed
  first, it sees no token and every request gets a 403.
- The stored hash is skipped by serde, so it cannot leak into a JSON
  response by mistake. But the `#[model]` macro derives `Debug`
  unconditionally, which this crate cannot override, so never `{:?}` a
  token into a log line.
- `tokenable_type` is the model's full module path (e.g.
  `app::models::User`). Moving the model to another module changes
  the stored name, and `revoke_all_for` then matches nothing for the
  old tokens. Use `revoke_all_for_type` with the old name, or
  re-issue the tokens.
- The secret is hashed with fast, unsalted SHA-256. That is safe
  here because the secret is a 40-character CSPRNG value (~238 bits):
  offline brute force is infeasible. A slow hash would be a breaking
  schema change with no security gain at this entropy, so the format
  was deliberately not changed.

## Limitations

- The guard loads users with the model's own query, so it works for
  model users. Users stored some other way need their own guard built
  on `Sanctum::find_token`. A token authenticates only the user type
  it was minted for (see Security).
- Tokens authenticate by bearer token only. There is no SPA cookie
  mode. Use the framework's session guard for browser sessions.
- The guard uses the framework's doc-hidden `model::__query` to find
  users generically (the same helper the framework's own `model::Users`
  provider uses), because `find` is a generated inherent method on
  each model rather than a trait method.
- Token-id existence is observable by timing (a known id costs a
  hash plus a write; an unknown id costs one lookup). Knowing an id
  exists is useless without its 238-bit secret, so there is no
  proportionate fix.
