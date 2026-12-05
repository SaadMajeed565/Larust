# rupirate-sanctum

API-token and SPA-cookie authentication for Laravel Rust, in the
spirit of [laravel/sanctum](https://github.com/laravel/sanctum) for
Laravel PHP.

This package is the gap the framework leaves: Laravel Rust 0.1.4 has
session auth and the `RequestGuard` pattern, but no
personal-access-token model and no first-party SPA mode. So this
crate adds both: tokens with abilities and expiry, a bearer-token
guard, and abilities middleware, plus cookie-based SPA auth
(stateful domains, a csrf-cookie endpoint, a stateful middleware,
and a dual-mode guard), test helpers (`acting_as`), and the token
hooks upstream exposes.

The full guide, with every step walked through, is in
[DOCUMENTATION.md](https://github.com/SaadMajeed565/rupirate/blob/main/rupirate/rupirate-sanctum/DOCUMENTATION.md).
This README is the short version. It gets you running.

## Install

From crates.io:

```toml
[dependencies]
rupirate-sanctum = "0.2.0"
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
// show created.plain_text_token now, e.g. `1|aB3...`
// (a prefix, 40 random chars, and an 8-char checksum)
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
sanctum.revoke(token).await?;                  // revoke one token (a transient token is a no-op)
sanctum.revoke_all_for(&user).await?;          // revoke all of a user's tokens
sanctum.prune_expired().await?;                // delete expired tokens, returns the count
sanctum.prune_expired_older_than(24).await?;   // delete tokens expired more than 24h ago
sanctum.list_tokens_for(&user).await?;         // a user's tokens, oldest first
sanctum.revoke_for_user(&user, token_id).await?; // revoke one of a user's tokens by id
sanctum.revoke_all_for_type("app::models::User", "42").await?; // by stored type + id
sanctum.current_token().await?;                // the current request's token (transient for SPA)
```

`list_tokens_for` is how an operator finds the leaked token to
revoke: the rows carry only the stored hash, never the plaintext,
so they are safe to show the user. `revoke_for_user` is scoped to
the user, so it cannot touch another user's token.
`revoke_all_for_type` is the escape hatch for tokens orphaned by a
user-model move or a deleted user (see Security).

## SPA authentication

For a first-party single-page app on the same top-level domain,
Sanctum also authenticates by session cookie. The SPA and the API
share the domain (they may be different subdomains). The flow:

1. Set the SPA's origin in `SANCTUM_STATEFUL_DOMAINS`
   (comma-separated), e.g. `SANCTUM_STATEFUL_DOMAINS=localhost,localhost:3000,app.example`.
   The default is the localhost list, for local development.
2. The SPA calls `GET /sanctum/csrf-cookie` before logging in.
   The response sets the `XSRF-TOKEN` cookie. (The provider
   registers this route when `routes` is on, the default.)
3. The SPA logs in through the app's normal session login. Later
   requests carry the session cookie.
4. On the API routes, attach `EncryptCookies` and
   `EnsureFrontendRequestsAreStateful` before the guard:

```rust
use laravel::cookie::EncryptCookies;
use rupirate_sanctum::EnsureFrontendRequestsAreStateful;

routing.api(|route| {
    route
        .middleware(EncryptCookies::default())
        .middleware(EnsureFrontendRequestsAreStateful)
        .middleware(Authenticate::via::<SanctumGuard<User>>())
        .group(|route| {
            route.get("/me", me);
        });
});
```

`EncryptCookies` is required: the session cookie is encrypted,
and the session cannot be read from an encrypted cookie. Without
it, first-party requests silently get a fresh empty session and a
`401`. The web group already includes it, so API routes in the web
group do not need this middleware for the session.

The guard then authenticates a first-party request from the
session, and a transient token with `["*"]` is stashed, so
`current_token()` returns a token and `can` is true for any ability.
A request from anywhere else never consults the session, so a
third-party site cannot ride a logged-in user's session. A
state-changing session request (anything but GET, HEAD, or
OPTIONS) must also pass a CSRF check: the `Sec-Fetch-Site:
same-origin` header, or a token matching the session's CSRF token
in the `X-CSRF-TOKEN` header (plain) or the `X-XSRF-TOKEN` header
(the encrypted XSRF-TOKEN cookie value, as JavaScript sends it).
A failed CSRF check is a `419`. The `_token` form field is not
read, so form clients send the token in a header.

A bearer token still works on the same routes, with or without an
Origin header. The guard tries, in order: a test's `acting_as`,
a first-party session, then the bearer token.

## Testing

Authenticate as a user in a feature test without issuing a real
token:

```rust
let sanctum = app.resolve::<Sanctum>().await;
sanctum.acting_as(&user, &["read"]);
// requests are now authenticated as this user, with a transient
// token carrying ["read"]
sanctum.stop_acting_as(); // guests again
```

`acting_as` is for tests only. It lives on the service until
`stop_acting_as` or the application is dropped, and it never
touches the database. Production code that calls it authenticates
every later request as that user.

## Commands

```console
$ laravel sanctum:prune-expired
$ laravel sanctum:prune-expired --hours 48
```

`sanctum:prune-expired` deletes tokens that expired more than 24
hours ago (upstream Laravel's default) and prints how many were
pruned. `--hours` changes the window; `--hours 0` deletes every
expired token. When `SANCTUM_EXPIRATION` is set, tokens created
more than `expiration + hours` ago are deleted too, even when they
have no expiry of their own. Run it on a schedule, daily is enough.
Tokens without an expiry are never pruned by the default run. The
same thing is available in code as `Sanctum::prune_expired()` and
`Sanctum::prune_expired_older_than(hours)`.

## Configuration

| Setting | Env | Default |
| --- | --- | --- |
| Token lifetime, in minutes (`0` = never expires) | `SANCTUM_EXPIRATION` | `0` |
| Refresh `last_used_at` on each authentication | `SANCTUM_REFRESH_LAST_USED_AT` | `true` |
| First-party origins for SPA auth, comma-separated | `SANCTUM_STATEFUL_DOMAINS` | `localhost,localhost:3000,127.0.0.1,127.0.0.1:8000,::1` |
| Prefix for new token secrets | `SANCTUM_TOKEN_PREFIX` | `` (empty) |
| Register the `csrf-cookie` route | `SANCTUM_ROUTES` | `true` |
| URL prefix for the `csrf-cookie` route | `SANCTUM_PREFIX` | `sanctum` |

Pass an explicit expiry to `create_token` to override the default for
one token. Turn `SANCTUM_REFRESH_LAST_USED_AT` off on read-heavy APIs
or on SQLite: every authentication then stops performing a database
write, so concurrent requests no longer serialize on the token row's
write lock.

The app URL (`APP_URL`) is read for
`Sanctum::current_application_url_with_port`, but it is NOT added to
the stateful list automatically: add the production domain to
`SANCTUM_STATEFUL_DOMAINS` explicitly.

## Token hooks

Two hooks let the application customise how tokens are found and
whether they authenticate, upstream Laravel's
`getAccessTokenFromRequestUsing` and
`authenticateAccessTokensUsing`:

```rust
// Find the token somewhere other than the Authorization header.
sanctum.set_token_retrieval_callback(|request| {
    request.header("x-api-token").map(str::to_owned)
});
// Refuse a valid token (returning false), or allow it (true).
// The callback cannot admit a token that failed Sanctum's checks.
sanctum.set_token_authentication_callback(|token, valid| {
    valid && token.name != "suspended"
});
```

A retrieval callback that returns `None` falls back to the bearer
header. Never accept a token from a place an attacker can set
without the user knowing, such as a query parameter on a GET that a
browser follows.

## Events

A successful bearer-token authentication fires a
`TokenAuthenticated` event carrying the token row (hash only, never
the plaintext). Listen for it to record a token's last-seen IP or
alert on a new device:

```rust
use laravel::event::Event;
use rupirate_sanctum::TokenAuthenticated;

async fn on_token_authenticated(event: Event<TokenAuthenticated>) {
    let _ = event.token.id;
}
```

Session-authenticated (SPA) requests and `acting_as` do not fire it:
those are not token authentications. A listener that fails does not
fail the request.

## How it works

- A token's plaintext is `{id}|{secret}`. The secret is the
  configured prefix, 40 random characters, and an 8-character
  crc32b checksum (upstream Laravel's format), so a truncated or
  mistyped token is recognisable. The `personal_access_tokens`
  row stores the SHA-256 hash of the secret, the owning user's type
  and id, a name, abilities as a JSON array, and optional `last_used_at`
  / `expires_at` timestamps. A leaked database never reveals a usable
  token. Tokens issued before 0.2.0 (a 40-character secret, no
  prefix, no checksum) still authenticate: the lookup hashes
  whatever secret is presented.
- The guard reads the `Authorization: Bearer` token, checks the secret
  against the stored hash in constant time, rejects expired tokens and
  bearer tokens over 256 characters (plus the prefix length), refreshes `last_used_at` (unless
  `SANCTUM_REFRESH_LAST_USED_AT` is off), verifies the token belongs
  to the guard's user type, loads the user with the model's own query,
  and stashes the token id in the context (`sanctum_token_id`) so the
  abilities middleware and handlers can reload the token with
  `Sanctum::current_token()` (which re-checks expiry on every call).
  Before the bearer token, it checks a test's `acting_as` and, for
  first-party requests, the session, stashing a transient token
  (id `0`, never stored) in the context instead.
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
  `PersonalAccessToken::cant(ability)` is the inverse of `can`.
- A stolen bearer token is fully usable. There is no token binding
  (no DPoP/mTLS). Treat tokens like passwords: set an expiry, watch
  the auth-failure logs, and revoke on suspicion.
- The crate has no rate limiting of its own on the bearer path.
  Rate-limit bearer-guarded routes with the framework's throttle
  middleware, and monitor auth failures. The csrf-cookie route is a
  web route, so the web group's throttle applies if the app sets
  one.
- Put the guard middleware before the abilities middleware. The
  abilities middleware reads the token id the guard stashed; placed
  first, it sees no token and every request gets a 403.
- For SPA mode, a request from a non-stateful origin never
  consults the session, and a state-changing session request needs
  a CSRF token (or `Sec-Fetch-Site: same-origin`). The session
  cookie is `HttpOnly` and `SameSite=Lax` by default; the
  XSRF-TOKEN cookie is not `HttpOnly`, so JavaScript can read it
  and send it back in `X-XSRF-TOKEN`.
- `acting_as` is test-only. Production code that calls it
  authenticates every later request as that user, until
  `stop_acting_as` or the application is dropped.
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
  was deliberately not changed. The checksum is not a secret and is
  not verified on lookup; the hash is the check.

## Limitations

- The guard loads users with the model's own query, so it works for
  model users. Users stored some other way need their own guard built
  on `Sanctum::find_token`. A token authenticates only the user type
  it was minted for (see Security).
- There is no custom token model (`usePersonalAccessTokenModel` in
  PHP). The token model is a concrete `#[model]` struct, and making
  the crate generic over it would be a breaking change. The token
  hooks (retrieval and authentication callbacks) are the way to
  customise token auth.
- There is no `sanctum.guard` config: the framework has one session
  guard per application, and the guard checks the session for its
  own user type.
- There is no `AuthenticateSession` middleware: the framework's
  session guard already invalidates sessions on password change.
- The guard uses the framework's doc-hidden `model::__query` to find
  users generically (the same helper the framework's own `model::Users`
  provider uses), because `find` is a generated inherent method on
  each model rather than a trait method.
- Token-id existence is observable by timing (a known id costs a
  hash plus a write; an unknown id costs one lookup). Knowing an id
  exists is useless without its 238-bit secret, so there is no
  proportionate fix.
