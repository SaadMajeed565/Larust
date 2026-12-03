# rupirate-sanctum

API-token authentication for Laravel Rust, in the spirit of
[laravel/sanctum](https://github.com/laravel/sanctum) for Laravel PHP.

This package is only the gap the framework leaves: Laravel Rust 0.1.4
has session auth and the `RequestGuard` pattern, but no
personal-access-token model. So this crate adds one — tokens with
abilities and expiry, a bearer-token guard, and abilities middleware —
and nothing else. SPA cookie auth is deliberately not built: the
framework's session guard already covers it.

## Install

```toml
[dependencies]
rupirate-sanctum = { path = "../rupirate/rupirate-sanctum" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_sanctum::SanctumServiceProvider);
})
```

Run the app's migrations once — the provider registers the
`personal_access_tokens` table migration.

## Usage

Create a token for a user. The plaintext is shown once and cannot be
recovered later — only the SHA-256 hash of its secret is stored:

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
```

```bash
laravel sanctum:prune-expired
```

## Configuration

| Setting | Env | Default |
| --- | --- | --- |
| Token lifetime, in minutes (`0` = never expires) | `SANCTUM_EXPIRATION` | `0` |

Pass an explicit expiry to `create_token` to override the default for
one token.

## How it works

- A token's plaintext is `{id}|{secret}`. The `personal_access_tokens`
  row stores the SHA-256 hash of the secret, the owning user's type
  and id, a name, abilities as a JSON array, and optional `last_used_at`
  / `expires_at` timestamps. A leaked database never reveals a usable
  token.
- The guard reads the `Authorization: Bearer` token, checks the secret
  against the stored hash in constant time, rejects expired tokens,
  refreshes `last_used_at`, loads the user with the model's own query,
  and stashes the token id in the context (`sanctum_token_id`) so the
  abilities middleware and handlers can reload the token with
  `Sanctum::current_token()`.

## Limitations

- The guard loads users with the model's own query, so it works for
  model users. Users stored some other way need their own guard built
  on `Sanctum::find_token`.
- Tokens authenticate by bearer token only. There is no SPA cookie
  mode — use the framework's session guard for browser sessions.
- The guard uses the framework's doc-hidden `model::__query` to find
  users generically (the same helper the framework's own `model::Users`
  provider uses), because `find` is a generated inherent method on
  each model rather than a trait method.
