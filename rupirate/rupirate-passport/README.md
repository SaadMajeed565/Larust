# rupirate-passport

An OAuth2 authorization server for Laravel Rust — the laravel/passport
idea, in Rust.

Clients, authorization codes with PKCE, client credentials, refresh
tokens, personal access tokens, scopes, revocation (RFC 7009), and
token introspection (RFC 7662). Tokens are opaque random strings; only
their SHA-256 is stored, so a stolen database dump doesn't hand out
live tokens. The password grant is deliberately not included.

## Install

```toml
[dependencies]
rupirate-passport = { path = "../rupirate/rupirate-passport" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_passport::PassportServiceProvider);
})
```

Then run `migrate` once — the package ships migrations for the
`oauth_clients`, `oauth_access_tokens`, `oauth_refresh_tokens`, and
`oauth_auth_codes` tables.

## Routes

All under `/oauth` by default. Set `routes = false` in config to
register them yourself.

| Route | What it does |
|---|---|
| `GET /oauth/authorize` | The consent screen (signed-in users; guests go to `login_url`) |
| `POST /oauth/authorize` | Approve or deny the authorization |
| `POST /oauth/token` | Exchange a code, refresh a token, or client credentials |
| `POST /oauth/revoke` | Revoke a token (RFC 7009) |
| `POST /oauth/introspect` | Token introspection (RFC 7662) |

## Config

```rust
use rupirate_passport::PassportConfig;

// Defaults: routes on, prefix "/oauth", login "/login", access tokens
// 60 minutes, refresh tokens 14 days, auth codes 10 minutes,
// personal tokens 1 year, no scopes configured.
```

| Key | Env | Default | Meaning |
|---|---|---|---|
| `routes` | `PASSPORT_ROUTES` | `true` | Register the `/oauth` routes |
| `prefix` | `PASSPORT_PREFIX` | `"/oauth"` | Where the routes live |
| `login_url` | `PASSPORT_LOGIN_URL` | `"/login"` | Where guests are sent to sign in |
| `access_token_minutes` | `PASSPORT_ACCESS_TOKEN_MINUTES` | `60` | Access-token lifetime |
| `refresh_token_minutes` | `PASSPORT_REFRESH_TOKEN_MINUTES` | `20160` | Refresh-token lifetime (14 days) |
| `auth_code_minutes` | `PASSPORT_AUTH_CODE_MINUTES` | `10` | Authorization-code lifetime |
| `personal_token_minutes` | `PASSPORT_PERSONAL_TOKEN_MINUTES` | `525600` | Personal-token lifetime (1 year) |
| `scopes` | `PASSPORT_SCOPES` | `""` | The scopes the server grants, comma- or space-separated |

## Usage

Create a client:

```console
$ laravel passport:client --name "My App" --redirect https://app.example/callback
Client ID: 1
Client secret: AbCdEf...
```

The secret is shown once — only its hash is stored. Public clients
(no secret, PKCE instead) are created with
`Passport::create_public_client`.

Protect a route, and read the token in the handler:

```rust
use laravel::http::Request;
use rupirate_passport::{authenticate_with_passport, require_passport_scope, AccessToken};

route
    .get("/api/notes", notes)
    .middleware(authenticate_with_passport)
    .middleware(require_passport_scope("notes.read".to_string()));

pub async fn notes(request: Request) -> String {
    let token = request.extension::<AccessToken>().unwrap();
    format!("user {}", token.user_id.unwrap_or(0))
}
```

Work with tokens directly:

```rust
use laravel::container::Inject;
use rupirate_passport::Passport;

async fn issue(passport: Inject<Passport>) -> laravel::Result<String> {
    let pair = passport
        .personal_access_token(1, 1, "api", &[])
        .await
        .map_err(|error| laravel::Error::msg(error.to_string()))?;
    Ok(pair.access_token)
}
```

## Commands

| Command | What it does |
|---|---|
| `passport:client --name … --redirect … [--personal] [--user …]` | Create a client (prints the secret once) |
| `passport:token --user … --client … --name … [--scope …]` | Create a personal access token |
| `passport:purge` | Delete expired auth codes and expired or revoked tokens |

## Notes

- **Authorization codes are single-use.** Exchanging one revokes it,
  whether the exchange succeeds or not, so a stolen code can't be
  replayed. **Refresh tokens rotate** the same way.
- **PKCE** is verified on exchange: `S256` (the default) and `plain`
  challenges are both accepted.
- **Scopes are allow-listed.** A client may only ask for scopes in
  `scopes`; anything else is `invalid_scope`.
- **Introspection is client-scoped.** A token only answers to the
  client it was issued to; other clients get `active: false`.
- The authorize screen reads the signed-in user from the session
  guard (`_auth.web`), the same place the guard stores them. It does
  not re-validate the session fingerprint, so a session invalidated
  after login (for example by a password change) can still authorize
  until it expires — run the `Authenticate` middleware on the
  authorize routes if that matters to you.
