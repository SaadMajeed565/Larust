# Sanctum

## What is Sanctum?

Sanctum gives your Laravel Rust app personal access tokens. A user
creates a token, usually from a settings page or a command line, and
then calls your API with that token instead of signing in each time.
The token is a long random string. It is shown once, when it is
created. After that, only its hash is stored, so even a leaked
database never reveals a usable token.

This is the same idea as Laravel Sanctum for PHP, built for Laravel
Rust. It covers two gaps in the framework. Laravel Rust 0.1.4 has
session auth and the `RequestGuard` pattern, but no personal access
token model and no first-party SPA mode. Sanctum adds both: the
token model, a bearer token guard, and abilities middleware, plus
cookie-based SPA auth (stateful domains, a csrf-cookie endpoint, a
stateful middleware, and a dual-mode guard).

A token belongs to one user and carries a list of abilities, like
`notes:read` or `notes:write`. A route can demand a token, and can
demand that the token has a given ability. A token can expire. A
token can be revoked. That is the token half of the crate.

The other half is SPA auth. A first-party single-page app on the
same top-level domain signs in through the app's normal session
login, and then calls the API with the session cookie. Sanctum
authenticates those requests from the session, but only when they
come from a first-party origin, and only with a CSRF check on
state-changing requests. See [SPA authentication](#spa-authentication).

This guide walks through the whole thing in order: install, a
working example, each operation, how it works inside, and what to
watch in production. The README is the short version. This is the
complete guide.

## Installation

### Add the dependency

Add the crate to your app's `Cargo.toml`. From crates.io:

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

### Register the provider

Register the provider in your app. It wires up three things: the
`Sanctum` service, the `sanctum:prune-expired` command, and the
`personal_access_tokens` table migration.

```rust
use laravel::Application;

Application::configure().with_providers(|providers| {
    providers.add(rupirate_sanctum::SanctumServiceProvider);
});
```

### Run the migrations

Run your app's migrations once. The provider registers two
migrations. The first creates the `personal_access_tokens` table.
The second adds the indexes the token lookups need. The framework's
migrations are forward only, so there is no down migration. See
[Reference](#reference) for the table columns.

That is the whole install. There is no config file to write. The
six settings Sanctum has come from environment variables, and all
have defaults. See [Configuration](#configuration).

## Quickstart

This section builds a working API in one pass. The app is a notes
API. It has a `User` model. A user creates a token, then calls the
API with it.

First, the `User` model. Sanctum works with model users, so the
model carries the framework's `Authenticatable` derive:

```rust
use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::model;
use laravel::time::Timestamp;

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

Next, register the guard as a service. The guard is per user type,
so the application registers it itself. The provider does not do
this for you, because it cannot know which model is your user.

```rust
use laravel::Application;
use rupirate_sanctum::SanctumGuard;

Application::configure()
    .with_services(|services| {
        services.singleton(|_| async move {
            Ok(SanctumGuard::<User>::new())
        });
    });
```

Now create a token. This handler is session authed, so the user is
already signed in when it runs. It makes a token and returns the
plaintext. This is the only time the plaintext exists. Show it to
the user now, and tell them to store it somewhere safe, because it
cannot be recovered later.

```rust
use laravel::auth::Authenticated;
use laravel::container::Inject;
use laravel::http::Json;
use laravel::prelude::*;
use rupirate_sanctum::Sanctum;
use serde_json::json;

pub async fn create_token(
    sanctum: Inject<Sanctum>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Json<serde_json::Value>> {
    let token = sanctum
        .create_token(&user, "laptop", &["notes:read", "notes:write"], None)
        .await?;
    Ok(Json(json!({ "token": token.plain_text_token })))
}
```

The token looks like `42|aB3dE5fG7hJ9kL2mN4pQ6rS8tU0vW1xY3zA5bC7dE9fG0hJ2`. The
number before the `|` is the token's id in the database. The 48
characters after it are the secret: 40 random characters and an
8-character checksum. Only the hash of the secret is stored.

Now protect a route. The guard checks the token. The abilities
middleware checks what the token may do. The order matters: the
guard first, then the abilities check. The guard stashes the token
id, and the abilities middleware reads it back. Put the abilities
middleware first and it sees no token, so every request gets a 403,
even with a valid token.

```rust
use laravel::auth::{Authenticate, Authenticated};
use laravel::prelude::*;
use rupirate_sanctum::{CheckAbilities, SanctumGuard};

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate::via::<SanctumGuard<User>>())
        .group(|route| {
            route.get("/me", me);
        });

    route
        .middleware(Authenticate::via::<SanctumGuard<User>>())
        .middleware(CheckAbilities::new(["notes:write"]))
        .group(|route| {
            route.post("/notes", store_note);
        });
}
```

A handler reads the signed-in user from the `Authenticated`
extractor, the same as with session auth:

```rust
use laravel::auth::Authenticated;
use laravel::http::Json;
use serde_json::json;

pub async fn me(Authenticated(user): Authenticated<User>) -> Json<serde_json::Value> {
    Json(json!({ "id": user.id, "email": user.email }))
}
```

Call it. The token goes in the `Authorization` header as a bearer
token:

```bash
curl -H "Authorization: Bearer <redacted>|aB3dE5fG7hJ9kL2mN4pQ6rS8tU0vW1xY3zA5bC7dE9fG0hJ2" \
  http://localhost:8000/me
```

The response is the user:

```json
{ "id": 42, "email": "ada@example.com" }
```

A request with no token, or a token the guard cannot authenticate,
gets a 401. A request whose token lacks the ability the route
demands gets a 403. A token with `["*"]` grants every ability.

That is the whole flow. The rest of this guide covers each piece in
detail.

## What a token is

A token has two parts. The plaintext is `{id}|{secret}`. The id is
the token's row id in the `personal_access_tokens` table. The secret
is the configured prefix, 40 random alphanumeric characters, and an
8-character crc32b checksum, about 238 bits of entropy in the
random part. The checksum is not a secret and is not verified on
lookup; it only helps a human spot a truncated or mistyped token.
The plaintext is shown exactly once, when the token is created. The
database stores only the SHA-256 hash of the secret, never the
plaintext. A leaked database never reveals a usable token, because
the hash cannot be turned back into the secret, and guessing a
238-bit secret is infeasible. Tokens issued before 0.2.0 (a
40-character secret, no prefix, no checksum) still authenticate:
the lookup hashes whatever secret is presented.

The row also stores who the token belongs to, a human name, the
abilities as a JSON array, and two timestamps. The owner is stored
as a type and an id: `tokenable_type` is the model's full module
path, for example `app::models::User`, and `tokenable_id` is the
user's id, serialized the way the framework's session stores ids.
`last_used_at` records when the token last authenticated a request.
`expires_at` records when the token stops working, or is empty when
the token never expires. See [Reference](#reference) for the full
column list.

## Creating tokens

Create a token with `Sanctum::create_token`. Resolve the service
from the container, or take it as an `Inject<Sanctum>` in a handler.

```rust
let sanctum = app.resolve::<Sanctum>().await;
let created = sanctum
    .create_token(&user, "laptop", &["notes:read", "notes:write"], None)
    .await?;
// show created.plain_text_token now, e.g. `42|aB3dE5...`
// (a prefix, 40 random chars, and an 8-char checksum)
```

The arguments, in order:

- `user`: the user the token belongs to. Any model that implements
  `Authenticatable`.
- `name`: a human name for the token, like `laptop` or `ci-deploy`.
  It is shown when the user lists their tokens, so they can tell
  them apart. At most 255 characters.
- `abilities`: the abilities the token grants, like
  `["notes:read", "notes:write"]`. Use `["*"]` for every ability.
  At most 100 abilities, each at most 255 characters and never
  empty. Abilities are stored verbatim. They are exact,
  case-sensitive strings, so `"read"`, `"Read"`, and `"read "` are
  three different abilities. Never pass user input through as
  abilities.
- `expires_at`: an explicit expiry for this one token, as a
  `Timestamp`. Pass `None` to use the configured default, or no
  expiry when the default is `0`.

The call returns a `NewAccessToken` with two fields: `token`, the
stored row, and `plain_text_token`, the `{id}|{secret}` string.
Show the plaintext to the user now. It cannot be recovered later.
If the user loses it, revoke the token and make a new one.

The call fails with a clear error when the inputs break the caps,
or when an absurd configured expiry is out of range. The expiry
math is checked end to end, so a bad value fails the call instead
of panicking the request. See [Security](#security).

When a token is created, an info log line records the token id, the
user type, the user id, and the name. No log line ever carries a
token or secret value.

## Protecting routes

Protect a route with the guard. The guard authenticates in three
ways, in order: a test's `acting_as`, a first-party session (SPA
mode), then the bearer token. This section is the bearer-token
way. The other two are in [SPA authentication](#spa-authentication)
and [Testing](#testing).

For a bearer token, the guard reads the `Authorization: Bearer`
header, looks the token up, checks the secret against the stored
hash in constant time, rejects expired tokens, and loads the
owning user. It only loads the user when the token belongs to the
guard's user type. A token minted for `User` never authenticates as
`Admin`, even when both are id 1. The check runs before the token id
is stashed and before the user id is parsed, so a cross-type token
also cannot crash the request through a key type mismatch. There is
no opt-out. An app that relied on cross-type auth was relying on a
bug. See [Security](#security).

Register the guard as a service, then attach it with
`Authenticate::via`:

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
                .group(|route| {
                    route.get("/me", me);
                });
        });
    });
```

Inside a handler, the signed-in user is available as an
`Authenticated<User>` extractor, the same as with session auth. A
handler that takes `Authenticated<User>` only runs when the guard
authenticated a user.

A request the guard cannot authenticate gets a 401. That covers a
missing header, an unknown token id, a wrong secret, and an expired
token. Each failure is logged as a warning with the token id and
the reason, never the secret, so a leaked token being probed is
detectable. A successful authentication logs at debug, so normal
traffic stays quiet.

The guard loads the user with the model's own query, so it works
for model users. Users stored some other way need their own guard
built on `Sanctum::find_token`. See [How it works](#how-it-works).

## SPA authentication

A first-party single-page app signs in through the app's normal
session login and then calls the API with the session cookie. The
SPA and the API share the same top-level domain. They may be
different subdomains, for example the SPA at `app.example` and the
API at `api.example`, but not different domains. That is the
first-party rule, and it is what keeps a third-party site from
riding a logged-in user's session.

The flow, in order:

1. **Tell Sanctum which origins are first-party.** Set
   `SANCTUM_STATEFUL_DOMAINS` to a comma-separated list of `host`
   or `host:port` values, for example
   `SANCTUM_STATEFUL_DOMAINS=localhost,localhost:3000,app.example`.
   The default is the localhost list, for local development. The
   app URL is not added automatically: add the production domain
   explicitly. An empty list disables SPA mode entirely, and the
   guard then only accepts bearer tokens.
2. **The SPA gets a CSRF cookie.** Before logging in, the SPA
   calls `GET /sanctum/csrf-cookie`. The provider registers this
   route when `routes` is on (the default). The response is an
   empty 204, or a JSON 204 when the request wants JSON, and it
   sets the `XSRF-TOKEN` cookie. The cookie is the point: the SPA
   sends its value back in an `X-XSRF-TOKEN` header on
   state-changing requests.
3. **The SPA logs in.** Through the app's normal session login, a
   web route. Later requests carry the session cookie.
4. **The API routes run the stateful middleware and the guard.**
   On API routes, attach `EncryptCookies` and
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

`EncryptCookies` is required. The session cookie is encrypted
(the web group's `EncryptCookies` encrypts it when the user logs
in), and the session cannot be read from an encrypted cookie.
Without it, first-party requests silently get a fresh empty
session and a `401`. The web group already includes
`EncryptCookies` and `StartSession`, so API routes in the web
group do not need this middleware for the session. The guard's
first-party check still applies there.

How the guard decides, for each request:

- It reads the `Referer` header, else the `Origin` header. When
  neither is present, the request is not from a frontend, and the
  session is never consulted. When one is present, its scheme is
  stripped, a trailing `/` is ensured, and it is matched against
  each stateful domain as a `{domain}/*` glob. `*` matches any run
  of characters, so `*.example.com` covers every subdomain. The
  placeholder `__SANCTUM_CURRENT_REQUEST_HOST__` in a stateful
  domain is replaced by the request's own host before matching.
- When the request is from a frontend, the guard loads the session
  user through the framework's session guard. A third-party
  request never gets this far.
- A state-changing session request, anything but GET, HEAD, or
  OPTIONS, must also pass a CSRF check. The `Sec-Fetch-Site:
  same-origin` header vouches for the request, so it passes.
  Otherwise the token must match the session's CSRF token, in
  constant time, from the `X-CSRF-TOKEN` header (the plain token)
  or the `X-XSRF-TOKEN` header (the encrypted XSRF-TOKEN cookie
  value, as JavaScript sends it). A failed CSRF check is a `419`.
  The `_token` form field is not read, so form clients send the
  token in a header.
- A session-authenticated request gets a transient token with
  `["*"]`. It is an in-memory token, id `0`, never written to the
  database, so `current_token()` returns a token and `can` is
  true for any ability, upstream Laravel's `TransientToken`. Use
  `is_transient()` to tell it apart from a bearer token. Revoking
  a transient token is a no-op: nothing is stored, so there is
  nothing to delete.

A bearer token still works on the same routes, with or without an
Origin header. The guard tries, in order: a test's `acting_as`, a
first-party session, then the bearer token. A successful bearer
authentication fires the `TokenAuthenticated` event. A
session-authenticated request does not: it is not a token
authentication. See [Events](#events).

The session cookie is `HttpOnly` and `SameSite=Lax` by default.
The XSRF-TOKEN cookie is not `HttpOnly`, so JavaScript can read it
and send it back in `X-XSRF-TOKEN`. The login flow, in the SPA,
is: `GET /sanctum/csrf-cookie`, then `POST /login` with the
`X-XSRF-TOKEN` header, then API calls with the session cookie and
the same header on state-changing requests. When the session
expires, the API answers 401 or 419, and the SPA sends the user
back to login.

## Abilities

Abilities say what a token may do. There are two middleware, one
for "all of these" and one for "at least one of these".

`CheckAbilities` requires every listed ability:

```rust
route
    .middleware(Authenticate::via::<SanctumGuard<User>>())
    .middleware(CheckAbilities::new(["notes:read", "notes:write"]))
    .group(|route| {
        route.post("/notes", store_note);
    });
```

`CheckAbility` requires at least one listed ability:

```rust
route
    .middleware(Authenticate::via::<SanctumGuard<User>>())
    .middleware(CheckAbility::new(["notes:read", "notes:write"]))
    .group(|route| {
        route.get("/notes", list_notes);
    });
```

Both take any list of strings. A token with `["*"]` grants
everything. A request with no token, or a token missing an ability,
gets a 403.

An empty ability list denies. `CheckAbilities::new([])` lets
nothing through, and `CheckAbility` with an empty list also denies.
If a route needs no ability check, do not attach the middleware at
all. A gate with no requirements is a gate that is always closed,
never always open.

You can also check abilities in code, on the token row. The
`PersonalAccessToken` model has `can`, `cant`, `can_all`, and
`can_any`:

```rust
let token = sanctum.current_token().await?;
if let Some(token) = token {
    if token.can("notes:write") {
        // the current token may write notes
    }
    if token.cant("notes:delete") {
        // the current token may not delete notes
    }
}
```

`cant` is the inverse of `can`, upstream Laravel's `tokenCant`.

`can` checks one ability, with `*` granting everything.
`can_all` checks every ability in the list and is false for an
empty list. `can_any` checks at least one. `abilities_list` parses
the stored JSON array. When the stored JSON is corrupt, it logs a
warning and yields no abilities, so a broken row fails closed
instead of granting anything.

## Expiry

Tokens never expire by default. `SANCTUM_EXPIRATION` is `0`, which
means no expiry, matching upstream Laravel. Set it to a number of
minutes to give new tokens a lifetime:

```bash
SANCTUM_EXPIRATION=43200
```

That gives new tokens 30 days. The setting only affects tokens
created after it is set. Existing tokens keep the expiry they were
created with.

Pass an explicit expiry to `create_token` to override the default
for one token:

```rust
use laravel::time::{Span, Timestamp};

let expires = Timestamp::now().checked_add(Span::new().try_minutes(60)?)?;
let created = sanctum
    .create_token(&user, "one-hour", &["notes:read"], Some(expires))
    .await?;
```

`is_expired` tells whether a token has expired. A token without an
expiry never expires. The guard rejects expired tokens at auth
time, and `current_token()` re-checks expiry on every call, so a
handler is never handed a token that expired after the request
started. Revocation needs no extra check: a revoked token's row is
deleted, so the lookup returns `None`.

Every successful authentication refreshes the token's
`last_used_at`, unless `SANCTUM_REFRESH_LAST_USED_AT` is off. That
write is a database write per request. On a read-heavy API, or on
SQLite where concurrent requests serialize on the token row's write
lock, turn it off:

```bash
SANCTUM_REFRESH_LAST_USED_AT=false
```

With it off, `last_used_at` stops updating, but authentication
keeps working and stops paying a write per request. See
[Configuration](#configuration).

## Finding and revoking tokens

A token is revoked by deleting its row. Once the row is gone, the
token stops working at once, because every authentication looks the
row up. There is no cache to wait for.

Revoke one token when you have the row:

```rust
sanctum.revoke(token).await?;
```

Revoke every token belonging to a user, for example when they sign
out everywhere or their account is compromised:

```rust
let count = sanctum.revoke_all_for(&user).await?;
```

`revoke_all_for` returns how many tokens were revoked.

When a token leaks, you need to find it first. `list_tokens_for`
returns a user's tokens, oldest first. The rows carry only the
stored hash, never the plaintext, so they are safe to show to the
user. Show the list on a settings page, let the user pick the
leaked token by its name and creation date, and revoke that one:

```rust
let tokens = sanctum.list_tokens_for(&user).await?;
for token in tokens {
    println!("{}: {} (created {})", token.id, token.name, token.created_at);
}
```

Then revoke that one token by id. `revoke_for_user` is scoped to
the user, so it cannot touch another user's token. It returns
whether a token was revoked:

```rust
let revoked = sanctum.revoke_for_user(&user, token_id).await?;
```

`find_token` looks a token up by its plaintext. It returns `None`
when the id is unknown, the secret does not match, or the token has
expired. A found token's `last_used_at` is refreshed, unless the
refresh config is off. Use it when building your own guard, or when
checking a token outside a request:

```rust
let found = sanctum.find_token("42|aB3dE5fG7hJ9kL2mN4pQ6rS8tU0vW1xY3zA5bC7dE9fG0hJ2").await?;
```

Tokens can be orphaned. The owner is stored as a type name plus an
id, and the type name is the model's full module path. Two things
orphan a token: the user is deleted while their tokens still exist,
or the model moves to another module, so the stored type name no
longer matches the model's current path. `revoke_all_for` then
matches nothing for the old tokens. The escape hatch is
`revoke_all_for_type`, which revokes by the stored type name and id
directly:

```rust
sanctum.revoke_all_for_type("app::models::User", "42").await?;
```

Prefer `revoke_all_for` when the user object still exists. Call it
before deleting a user, so their tokens die with the account. Use
`revoke_all_for_type` only for tokens already orphaned. See
[Security](#security).

Every revocation is logged at info with the token id, so the audit
trail shows what was taken back and when.

## Pruning expired tokens

Expired tokens sit in the table until they are deleted. They cannot
authenticate, but they take up space. `prune_expired` deletes every
expired token and returns how many were deleted:

```rust
let pruned = sanctum.prune_expired().await?;
```

The command does the same thing from the console:

```bash
laravel sanctum:prune-expired
laravel sanctum:prune-expired --hours 48
```

By default only tokens that expired more than 24 hours ago are
deleted (upstream Laravel's `--hours=24`): a token that expired
minutes ago is kept, so the auth-failure log still says "expired"
for it instead of "unknown token id", and an operator can still
see it in the audit log. Pass `--hours 0` to delete every
expired token. When `SANCTUM_EXPIRATION` is set, tokens created
more than `expiration + hours` ago are deleted too, even when they
have no expiry of their own. It prints how many tokens were pruned.
Schedule it daily so the table stays small:

```rust
schedule.command("sanctum:prune-expired").daily();
```

Pruning is logged at info with the count. Tokens without an expiry
are never pruned by the default run. In code, the command is
`Sanctum::prune_expired_older_than(hours)`;
`Sanctum::prune_expired()` deletes every expired token at once,
with no 24-hour grace period.

## Testing

Authenticate as a user in a feature test without issuing a real
token. `Sanctum::acting_as` is upstream Laravel's `Sanctum::actingAs`:

```rust
let sanctum = app.resolve::<Sanctum>().await;
sanctum.acting_as(&user, &["notes:read"]);
// requests are now authenticated as this user, with a transient
// token carrying ["notes:read"]
sanctum.stop_acting_as(); // guests again
```

The guard loads the user itself from the acting-as id, so a test
that deletes the user mid-test gets a guest, not a stale user. The
acting-as type is checked exactly like a bearer token's type: acting
as a `User` never authenticates as an `Admin`. The state lives on
the service until `stop_acting_as` or the application is dropped,
and it never touches the database, so no token is issued that could
leak anywhere.

`acting_as` is for tests only. Production code that calls it
authenticates every later request as that user. Do not call it in a
handler or a command.

## Customising token auth

Two hooks let the application change how tokens are found and
whether they authenticate. They are upstream Laravel's
`getAccessTokenFromRequestUsing` and
`authenticateAccessTokensUsing`.

A retrieval callback finds the token somewhere other than the
`Authorization` header. It receives the request and returns the
plaintext token (`{id}|{secret}`), or `None` to fall back to the
bearer header:

```rust
sanctum.set_token_retrieval_callback(|request| {
    request.header("x-api-token").map(str::to_owned)
});
```

Use it when tokens arrive somewhere else: a cookie, a query
parameter, a custom header. Never accept a token from a place an
attacker can set without the user knowing, such as a query
parameter on a GET that a browser follows. The returned string
still goes through the token lookup and the hash check, so a
garbage value authenticates nothing.

An authentication callback decides whether a token authenticates,
after Sanctum's own checks. It receives the token and whether the
token passed Sanctum's checks (known id, matching secret, right
user type, not expired). Returning `false` refuses a valid token.
Returning `true` cannot admit an invalid one: a token that failed
Sanctum's checks never authenticates, whatever the callback says:

```rust
sanctum.set_token_authentication_callback(|token, valid| {
    valid && token.name != "suspended"
});
```

Both hooks are set on the resolved service, usually once at boot.
The `with_*` variants (`with_token_retrieval_callback`,
`with_token_authentication_callback`) register the same hooks
while building the service by hand.

## Events

A successful bearer-token authentication fires a
`TokenAuthenticated` event, upstream Laravel's event of the same
name. It carries the token row. The row holds only the stored hash,
never the plaintext, so it is safe to log or pass to a listener:

```rust
use laravel::event::Event;
use rupirate_sanctum::TokenAuthenticated;

async fn on_token_authenticated(event: Event<TokenAuthenticated>) {
    // e.g. record the token's last-seen IP, or alert on a new device.
    let _ = event.token.id;
}
```

Register the listener with `ApplicationBuilder::with_events`.
Session-authenticated (SPA) requests and `acting_as` do not fire
it: those are not token authentications. An event with no listeners
dispatches successfully, so an application that does not listen for
it pays nothing. A listener that fails does not fail the request:
the guard logs the failure and continues.

## Configuration

Sanctum has six settings. All come from environment variables,
and all have defaults. The application can override them in
`src/config/` like any other section.

| Setting | Env | Default |
| --- | --- | --- |
| Token lifetime, in minutes (`0` = never expires) | `SANCTUM_EXPIRATION` | `0` |
| Refresh `last_used_at` on each authentication | `SANCTUM_REFRESH_LAST_USED_AT` | `true` |
| First-party origins for SPA auth, comma-separated | `SANCTUM_STATEFUL_DOMAINS` | `localhost,localhost:3000,127.0.0.1,127.0.0.1:8000,::1` |
| Prefix for new token secrets | `SANCTUM_TOKEN_PREFIX` | `` (empty) |
| Register the `csrf-cookie` route | `SANCTUM_ROUTES` | `true` |
| URL prefix for the `csrf-cookie` route | `SANCTUM_PREFIX` | `sanctum` |

Read the current config from the service:

```rust
let config = sanctum.config();
println!("expiry: {} minutes", config.expiration_minutes);
println!("refresh last used: {}", config.refresh_last_used_at);
println!("stateful domains: {:?}", config.stateful_domains);
```

`SANCTUM_EXPIRATION` sets the lifetime of new tokens in minutes.
`0` means tokens never expire. An absurd value, one the expiry
math cannot handle, fails `create_token` with a clear error instead
of panicking the request.

`SANCTUM_REFRESH_LAST_USED_AT` controls the per-authentication
write. On by default, matching upstream Laravel. Every successful
authentication then writes the token's `last_used_at`. Turn it off
on read-heavy APIs or on SQLite, where concurrent requests
serialize on the token row's write lock. With it off, `last_used_at`
stops updating and authentication stops paying a write per request.

`SANCTUM_STATEFUL_DOMAINS` lists the first-party origins that may
use cookie (SPA) authentication, as a comma-separated list of
`host` or `host:port` values. See [SPA authentication](#spa-authentication).
An empty list disables SPA mode entirely.

`SANCTUM_TOKEN_PREFIX` is added to every new token secret, before
the random part (upstream Laravel's `token_prefix`). Empty by
default. The prefix is part of the secret that gets hashed, so it
is not a secret itself: it is a label, useful when one application
issues tokens for several services and an operator wants to tell
them apart at a glance. Changing it does not invalidate tokens
already issued.

`SANCTUM_ROUTES` turns the provider's `GET /{prefix}/csrf-cookie`
endpoint on or off. Turn it off when the application registers the
route itself, or when the API has no SPA at all. `SANCTUM_PREFIX`
is the URL prefix for that route; upstream Laravel uses `sanctum`.

The app URL (`APP_URL`) is read for
`Sanctum::current_application_url_with_port`, but it is NOT added
to the stateful list automatically. Add the production domain to
`SANCTUM_STATEFUL_DOMAINS` explicitly.

## How it works

This section follows one request through the crate, and follows one
token from creation to revocation, so you can see what happens at
each step.

### A request with a token

Say Ada, user id 42, calls `GET /me` with the header
`Authorization: Bearer 42|aB3dE5...`. The route has the guard and
no abilities middleware.

First, the guard runs. It checks a test's `acting_as`: when a test
called `acting_as`, and the acting-as type matches this guard's
user type, the user is loaded and a transient token is stashed, and
the request is authenticated without a bearer token at all. Then
it checks the session, but only when the request comes from a
first-party frontend: its `Referer` or `Origin` must match a
stateful domain. When it does, the session user is loaded and a
transient token with `["*"]` is stashed. A third-party request
never gets this far. A state-changing session request must also
pass the CSRF check, or it gets a `419`. Only when neither of
those applies does the guard read the bearer token.

It hands the plaintext to `Sanctum::find_token`. That method
rejects the token at once when it is longer than 256 characters
plus the configured prefix length, before hashing it and before
touching the database. Then it splits the plaintext on `|`. The
part before the `|` is the id, `42`. The part after it is the
secret. It loads the row with that id. When the row is missing, it
logs a warning with the id and returns `None`. When the row exists,
it hashes the presented secret with SHA-256 and compares it to
the stored hash in constant time. A wrong secret logs a warning
with the id and returns `None`. Then it checks expiry. An expired
token logs a warning with the id and returns `None`. Then, unless
the refresh config is off, it writes the token's `last_used_at`.
A failed refresh never rejects a valid token. A success logs at
debug.

Next, the guard checks the token's type. The row says
`tokenable_type` is `app::models::User`, and the guard is
`SanctumGuard<User>`, so they match. When they do not match, the
guard logs a warning and returns `None`. This check runs before the
token id is stashed in the context and before the user id is
parsed, so a cross-type token cannot crash the request. A
token-authentication callback, when one is registered, may refuse
a valid token here, but it cannot admit one that failed the checks
above.

Then the guard stashes the token id in the request context, under
the key `sanctum_token_id`, and fires the `TokenAuthenticated`
event (a listener that fails does not fail the request), and loads
the user with the model's own query. The handler receives the user
through the `Authenticated` extractor.

When the route also has an abilities middleware, it runs after the
guard. It reloads the token from the stashed id, through
`current_token()`, which re-checks expiry. For a transient token
(id `0`) it rebuilds the row from the data the guard stashed. It
calls `can_all` for `CheckAbilities` or `can_any` for
`CheckAbility`. When the check fails, the request gets a 403. When
there is no token at all, it also gets a 403, because the
middleware sees no token id in the context.

### A token's life

A token is created by `create_token`. The service generates a
40-character random secret, adds the configured prefix and an
8-character crc32b checksum, hashes the whole secret with SHA-256,
and writes the row: the user type and id, the name, the hash, the
abilities as a JSON array, and the expiry. It returns the row plus
the plaintext. The plaintext is shown once and never stored.

The token authenticates requests as above, refreshing
`last_used_at` each time unless the refresh config is off.

The token dies in one of three ways. It expires, and the guard
starts rejecting it. It is revoked, and its row is deleted, so the
next lookup returns `None`. Or it is pruned, when the prune command
deletes expired rows. Revocation and pruning are logged at info
with the token id.

A transient token, by contrast, lives for one request. The guard
builds it in memory when a session or `acting_as` authenticates a
request, gives it id `0` and the abilities `["*"]` (or the
abilities the test passed to `acting_as`), and stashes it in the
request context. It is never written to the database, and revoking
it is a no-op.

## What it does not do

Sanctum is deliberately small. These are out of scope, by design:

- **No custom token model.** Upstream PHP has
  `usePersonalAccessTokenModel`; this crate does not. The token
  model is a concrete `#[model]` struct, and making the crate
  generic over it would be a breaking change. The token hooks,
  a retrieval callback and an authentication callback, are the
  way to customise token auth.
- **No `sanctum.guard` config.** Upstream lets the app choose the
  session guards to try. The framework has one session guard per
  application, so the guard checks the session for its own user
  type.
- **No `AuthenticateSession` middleware.** The framework's session
  guard already invalidates sessions on password change.
- **No token endpoints.** Sanctum registers exactly one route,
  `GET /{prefix}/csrf-cookie` (for SPA auth). There is no built-in
  endpoint for creating or revoking tokens. Your app writes those
  handlers, like the one in [Quickstart](#quickstart), using the
  `Sanctum` service.
- **No rate limiting on the bearer path.** Sanctum has no
  rate-limiting middleware. Rate-limit bearer-guarded routes with
  the framework's throttle middleware, and watch the auth-failure
  logs. See [Security](#security).
- **No token binding.** A stolen bearer token is fully usable.
  There is no DPoP or mTLS binding. Treat tokens like passwords.
  See [Security](#security).
- **Model users only.** The guard loads users with the model's own
  query. Users stored some other way need their own guard built on
  `Sanctum::find_token`.

## Security

This section states each caveat once. Other sections link here
instead of repeating them.

### The guard is strict about the user type

A token authenticates only the user type it was minted for.
`tokenable_type` must equal the guard's model type name. A token
minted for `User` never authenticates as `Admin`, even when both
are id 1. There is no opt-out. An app that relied on cross-type
auth was relying on a bug.

### An empty ability list denies

`CheckAbilities::new([])` lets nothing through, and
`can_all(&[])` is false. `CheckAbility` with an empty list also
denies. If a route needs no ability check, do not attach the
middleware at all.

### Tokens never expire by default

`SANCTUM_EXPIRATION` stays `0`, matching upstream Laravel. Set it
to a real lifetime in production. Pass an explicit expiry to
`create_token` for short-lived tokens. Record token ids at
creation, and use `list_tokens_for` plus `revoke_for_user` to find
and revoke a leaked token instead of deleting all of the user's
tokens.

### Audit logging uses the log facade

Token creation, auth success at debug, auth failure at warn with
the token id and the reason, cross-type guard rejection at warn,
and revocation and pruning at info, all go through the `log`
facade. No line ever carries a token or secret value. Retention is
the application's logger configuration. Watch the auth-failure
warnings. A leaked token being probed shows up there.

### `current_token()` re-checks expiry

`current_token()` re-checks expiry on every call, so a handler is
never handed a token that expired after the request started.
Revocation needs no extra check: a revoked token's row is deleted,
so the lookup returns `None`.

### Indexes ship as a new migration

The indexes on `(tokenable_type, tokenable_id)` and `expires_at`
ship in a new forward-only migration. The framework's migrations
are forward only, so there is no down migration.

### Orphaned tokens are the application's job

Call `revoke_all_for` before deleting a user, so their tokens die
with the account. Tokens already orphaned, by a deleted user or by
a model move, are cleaned up with `revoke_all_for_type` and the
stored type name plus id. Moving a model to another module changes
its stored type name, and `revoke_all_for` then matches nothing
for the old tokens, so use `revoke_all_for_type` with the old name,
or re-issue the tokens.

### Treat tokens like passwords

A stolen bearer token is fully usable. There is no token binding,
no DPoP, no mTLS. Set an expiry, watch the auth-failure logs, and
revoke on suspicion. The secret is hashed with fast, unsalted
SHA-256. That is safe here because the secret is a 40-character
CSPRNG value, about 238 bits, so offline brute force is
infeasible. A slow hash would be a breaking schema change with no
security gain at this entropy, so the format was deliberately not
changed.

### SPA auth is first-party only

A session authenticates a request only when it comes from a
stateful domain. A third-party origin, or a request with no
`Referer` or `Origin`, never consults the session and gets a `401`
unless it carries a valid bearer token. The stateful list is the
only thing that decides this: do not add a wildcard or a domain
you do not own. A state-changing session request also needs a CSRF
token, or `Sec-Fetch-Site: same-origin`, or it gets a `419`.

### `acting_as` is test-only

`acting_as` authenticates every later request as that user until
`stop_acting_as` or the application is dropped. It never touches
the database and issues no token. Production code that calls it
has quietly authenticated everything. Call it only in tests.

### Rate-limit bearer routes in the app

Sanctum has no rate-limiting middleware. Rate-limit
bearer-guarded routes with the framework's throttle middleware,
and monitor auth failures. The csrf-cookie route is a web route,
so the web group's throttle applies if the app sets one.

### Never log a token

The stored hash is skipped by serde, so it cannot leak into a JSON
response by mistake. But the `#[model]` macro derives `Debug`
unconditionally, which this crate cannot override. Never print a
token with `{:?}` into a log line.

### Abilities are exact strings

Abilities are exact, case-sensitive strings. `"read"`, `"Read"`,
and `"read "` are three different abilities, and `"*"` grants
everything. Never pass user input through as abilities.
`create_token` caps the name at 255 characters, at most 100
abilities, each at most 255 characters and never empty.

### Token-id existence is timing-observable

Whether a token id exists is observable by timing: a known id
costs a hash plus a write, an unknown id costs one lookup. Knowing
an id exists is useless without its 238-bit secret, so there is no
proportionate fix.

## Production checklist

- Set `SANCTUM_EXPIRATION` to a real lifetime. The default `0`
  means tokens never expire.
- Run the migrations, including the indexes migration.
- Schedule `sanctum:prune-expired` daily.
- Rate-limit bearer-guarded routes with the framework's throttle
  middleware.
- Set up log retention and watch the auth-failure warnings.
- Decide how users create and revoke tokens, and build those
  handlers. Show the plaintext once and tell the user to store it.
- Call `revoke_all_for` before deleting a user.
- Decide the `SANCTUM_REFRESH_LAST_USED_AT` setting. On a
  read-heavy API, or on SQLite, turn it off to stop paying a
  database write per authentication.
- Never log a token, and never print one with `{:?}`.
- If you serve a first-party SPA, set `SANCTUM_STATEFUL_DOMAINS`
  to the production domains explicitly (the app URL is not added
  automatically), and put `EncryptCookies` before
  `EnsureFrontendRequestsAreStateful` on API routes.

## Troubleshooting

**Every request gets a 401.** The guard cannot authenticate the
token. Check the logs. An unknown token id, a wrong secret, or an
expired token each logs a warning with the id and the reason. Check
that the header is `Authorization: Bearer {id}|{secret}`, with the
`|` between the id and the secret. Check that the token was not
revoked. Check that the token belongs to the guard's user type: a
token minted for another model logs a cross-type warning and gets
a 401.

**Every request gets a 403, even with a valid token.** The
abilities middleware is probably placed before the guard. The
guard stashes the token id, and the middleware reads it back, so
the guard must run first. Put the guard middleware before the
abilities middleware. When the order is right, a 403 means the
token lacks the ability the route demands, or the ability list is
empty, which denies. Check the token's abilities with
`list_tokens_for`.

**A token works for one user type but not another.** That is the
strict type check doing its job. A token authenticates only the
user type it was minted for. Mint a token for the right model.

**A token stopped working after a model move.** Moving a model to
another module changes its stored type name. Old tokens still
carry the old name, so the guard rejects them and
`revoke_all_for` matches nothing. Use `revoke_all_for_type` with
the old type name and id to clean them up, then re-issue tokens.

**Concurrent requests are slow on SQLite.** Every successful
authentication writes the token's `last_used_at`, and concurrent
requests serialize on the token row's write lock. Set
`SANCTUM_REFRESH_LAST_USED_AT=false` to stop the write.

**The table keeps growing.** Expired tokens are not deleted on
their own. Schedule `sanctum:prune-expired` daily. Tokens without
an expiry are never pruned.

**A user lost their token.** The plaintext cannot be recovered.
Revoke the lost token and create a new one.

**A first-party SPA request gets a 401.** The guard never
consulted the session. Check that the request carries a `Referer`
or `Origin` matching a stateful domain: a missing header, or a
domain not in `SANCTUM_STATEFUL_DOMAINS`, means the request is not
from a frontend. Check that the session cookie is present. Check
that `EncryptCookies` runs before
`EnsureFrontendRequestsAreStateful` on the route: without it, the
session cookie cannot be read and every request gets a fresh
empty session. And check that the session is real: the SPA must
have logged in through a web route, not an API route, before it
can call the API.

**A state-changing SPA request gets a 419.** The CSRF check
failed. The request needs a token in `X-CSRF-TOKEN` or
`X-XSRF-TOKEN`, or a `Sec-Fetch-Site: same-origin` header. The
XSRF-TOKEN cookie comes from `GET /sanctum/csrf-cookie`; a
`POST /login` before that call has no CSRF cookie yet. GET, HEAD,
and OPTIONS requests do not need a token.

**`GET /sanctum/csrf-cookie` is a 404.** The provider only
registers the route when `routes` is on. Check `SANCTUM_ROUTES`.
The prefix is `SANCTUM_PREFIX`, `sanctum` by default, so the path
is `/sanctum/csrf-cookie` unless the app changed it.

## Reference

### `Sanctum` methods

| Method | What it does |
| --- | --- |
| `Sanctum::new(config)` | Build the service from a `SanctumConfig`. The provider does this. |
| `config()` | The service's configuration. |
| `current_token_id()` | The current request's token id from the context, if the guard authenticated one. `Some(0)` for a transient (SPA or `acting_as`) token. |
| `current_token()` | The current request's token from the context, if the guard authenticated one. Re-checks expiry on every call. Rebuilds a transient token when the id is `0`. |
| `create_token(user, name, abilities, expires_at)` | Create a token. Returns `NewAccessToken` with the row and the plaintext shown once. |
| `find_token(plain_text_token)` | Find the token a plaintext token names, or `None` when unknown, wrong, or expired. |
| `revoke(token)` | Revoke one token by deleting its row. A transient token is a no-op. |
| `revoke_all_for(user)` | Revoke every token belonging to a user. Returns the count. |
| `list_tokens_for(user)` | A user's tokens, oldest first. Rows carry only the stored hash. |
| `revoke_for_user(user, token_id)` | Revoke one of a user's tokens by id. Returns whether a token was revoked. |
| `revoke_all_for_type(type, id)` | Revoke every token stored under a type name and id. The escape hatch for orphaned tokens. |
| `prune_expired()` | Delete every expired token. Returns the count. |
| `prune_expired_older_than(hours)` | Delete every token expired more than `hours` ago. Returns the count. |
| `acting_as(user, abilities)` | Authenticate tests as a user, with a transient token. Test-only. |
| `stop_acting_as()` | Clear `acting_as`. Requests are guests again. |
| `set_token_retrieval_callback(cb)` / `with_token_retrieval_callback(cb)` | Find the token somewhere other than the `Authorization` header. |
| `set_token_authentication_callback(cb)` / `with_token_authentication_callback(cb)` | Decide whether a valid token authenticates. Cannot admit an invalid one. |
| `from_frontend(request)` | Whether a request comes from a stateful (first-party) origin. |
| `current_request_host(request)` | The request's host, as `from_frontend` sees it. |
| `current_application_url_with_port()` | The app URL from config, with a port appended when it has none. |

### Guard and middleware

| Item | What it does |
| --- | --- |
| `SanctumGuard::<User>::new()` | A `RequestGuard` for model users. Tries `acting_as`, then a first-party session, then `Authorization: Bearer {id}|{secret}`. Strict about the user type. |
| `EnsureFrontendRequestsAreStateful` | Middleware. Starts a session for requests from a stateful domain. Put `EncryptCookies` before it on API routes. |
| `CheckAbilities::new([...])` | Middleware. Lets through only requests whose token grants every listed ability. Empty list denies. |
| `CheckAbility::new([...])` | Middleware. Lets through only requests whose token grants at least one listed ability. Empty list denies. |
| `Authenticated<User>` | Extractor. The signed-in user in a handler. |

### Events

| Item | What it does |
| --- | --- |
| `TokenAuthenticated` | Event fired on a successful bearer-token authentication. Carries the token row. Not fired for SPA or `acting_as`. |

### `PersonalAccessToken`

| Field | What it holds |
| --- | --- |
| `id` | The token's row id. Also the id part of the plaintext. |
| `tokenable_type` | The owning user type, e.g. `app::models::User`. |
| `tokenable_id` | The owning user's id, serialized. |
| `name` | A human name, e.g. `laptop`. At most 255 characters. |
| `token` | The SHA-256 hex of the secret. Skipped by serde, so it never leaves the server in a JSON response. |
| `abilities` | Abilities as a JSON array, e.g. `["notes:read","notes:write"]` or `["*"]`. |
| `last_used_at` | When the token last authenticated a request. Empty when never used. |
| `expires_at` | When the token stops working. Empty when it never expires. |
| `created_at`, `updated_at` | Timestamps. |

| Method | What it does |
| --- | --- |
| `abilities_list()` | The token's abilities, parsed from JSON. Corrupt JSON logs a warning and yields none. |
| `can(ability)` | Whether the token grants one ability. `*` grants everything. |
| `cant(ability)` | The inverse of `can`. |
| `can_all(&[String])` | Whether the token grants every listed ability. False for an empty list. |
| `can_any(&[String])` | Whether the token grants at least one listed ability. |
| `is_expired()` | Whether the token has expired. Tokens without an expiry never do. |
| `is_transient()` | Whether the token is a transient (SPA or `acting_as`) token, id `0`. |
| `transient(type, id, abilities)` | Build an in-memory transient token for a user type and id. |

### `NewAccessToken`

| Field | What it holds |
| --- | --- |
| `token` | The stored token row. |
| `plain_text_token` | The `{id}|{secret}` plaintext. Show it once. It cannot be recovered later. |

### Configuration

| Setting | Env | Default |
| --- | --- | --- |
| Token lifetime, in minutes (`0` = never expires) | `SANCTUM_EXPIRATION` | `0` |
| Refresh `last_used_at` on each authentication | `SANCTUM_REFRESH_LAST_USED_AT` | `true` |
| First-party origins for SPA auth, comma-separated | `SANCTUM_STATEFUL_DOMAINS` | `localhost,localhost:3000,127.0.0.1,127.0.0.1:8000,::1` |
| Prefix for new token secrets | `SANCTUM_TOKEN_PREFIX` | `` (empty) |
| Register the `csrf-cookie` route | `SANCTUM_ROUTES` | `true` |
| URL prefix for the `csrf-cookie` route | `SANCTUM_PREFIX` | `sanctum` |

### Command

| Command | What it does |
| --- | --- |
| `laravel sanctum:prune-expired` | Delete every token expired more than 24 hours ago. Prints how many were pruned. |
| `laravel sanctum:prune-expired --hours 48` | Delete every token expired more than 48 hours ago. `--hours 0` deletes every expired token. |

### Migrations

| File | What it does |
| --- | --- |
| `2026_12_02_000000_create_personal_access_tokens_table.rs` | Creates the `personal_access_tokens` table. |
| `2026_12_04_000001_add_personal_access_token_indexes.rs` | Adds the index on `(tokenable_type, tokenable_id)` and the index on `expires_at`. |

The `personal_access_tokens` table columns: `id`, `tokenable_type`,
`tokenable_id`, `name`, `token` (unique), `abilities` (text),
`last_used_at` (nullable), `expires_at` (nullable), `created_at`,
`updated_at`. The framework's migrations are forward only, so there
is no down migration.
