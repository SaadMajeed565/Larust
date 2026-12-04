# rupirate-passport

An OAuth2 authorization server for Laravel Rust — the laravel/passport
idea, in Rust.

Clients, authorization codes with PKCE, client credentials, refresh
tokens, personal access tokens, scopes, revocation (RFC 7009), and
token introspection (RFC 7662). Tokens are opaque random strings; only
their SHA-256 is stored, so a stolen database dump doesn't hand out
live tokens. The password grant is deliberately not included.

On top of that core: OpenID Connect (ID tokens, UserInfo,
discovery), opt-in JWT access tokens, client management with
per-client lifetimes and scopes, the device authorization grant
(RFC 8628), pushed authorization requests (RFC 9126), and DPoP
sender-constrained tokens (RFC 9449). Each is documented in
[Rich features](#rich-features) below.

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
`oauth_clients`, `oauth_access_tokens`, `oauth_refresh_tokens`,
`oauth_auth_codes`, `oauth_device_codes`, `oauth_par_requests`, and
`oauth_dpop_jtis` tables.

## Routes

All under `/oauth` by default. Set `routes = false` in config to
register them yourself — but see [Registering the routes
yourself](#registering-the-routes-yourself): the authorize routes
must run behind the framework's `Authenticate` middleware, or guests
can reach the consent screen.

| Route | What it does |
|---|---|
| `GET /oauth/authorize` | The consent screen (signed-in users; guests go to `login_url`) |
| `POST /oauth/authorize` | Approve or deny the authorization |
| `POST /oauth/token` | Exchange a code, refresh a token, or client credentials |
| `POST /oauth/revoke` | Revoke a token (RFC 7009) |
| `POST /oauth/introspect` | Token introspection (RFC 7662) |
| `POST /oauth/device/code` | Request a device code pair (RFC 8628) |
| `GET /oauth/device` | The device verification page (signed-in users) |
| `POST /oauth/device` | Approve or deny a device request |
| `POST /oauth/par` | Push an authorization request (RFC 9126) |
| `GET /.well-known/jwks.json` | The public key, as a JWKS (app root, not under the prefix) |
| `GET /.well-known/openid-configuration` | The OIDC discovery document (app root) |
| `GET /.well-known/oauth-authorization-server` | The RFC 8414 authorization-server metadata (app root) |
| `GET /oauth/userinfo`, `POST /oauth/userinfo` | OpenID Connect UserInfo |
| `GET /oauth/logout` | RP-initiated logout (OIDC) |
| `GET /oauth/check_session` | The OIDC session-management iframe |
| `POST /oauth/consent/revoke` | Forget a user's remembered consent (session auth) |
| `GET /oauth/tokens` | List the current user's tokens and authorized clients (session auth, JSON) |
| `POST /oauth/tokens/{id}/revoke` | Revoke one of the current user's tokens (session auth) |
| `GET /oauth/authorized-apps` | List the clients the user has authorized (session auth, JSON) |
| `POST /oauth/authorized-apps/{client_id}/revoke` | Revoke all of a user's tokens for one client, and forget its remembered consent (session auth) |
| `POST /oauth/register` | Dynamic client registration (RFC 7591) |
| `GET/PUT/DELETE /oauth/register/{client_id}` | Read, update, or delete a registered client (RFC 7592) |
| `POST /oauth/bc-authorize` | Start a CIBA backchannel authentication (CIBA Core §7.1) |
| `GET /oauth/admin/clients`, `/tokens`, `/stats`, `/audit` | The admin JSON API (gated — see below) |

The token, revoke, introspect, device-code, PAR, registration, and
CIBA routes are rate-limited (`token_rate_limit_per_minute`, default
60/min). The
authorize and device routes run behind the framework's `Authenticate`
middleware, so a guest never reaches the consent screen — they are
sent to the login page (`login_url`), or get a 401 when the app
configures no login page.

## Config

```rust
use rupirate_passport::PassportConfig;

// Defaults: routes on, prefix "/oauth", login "/login", access tokens
// 60 minutes, refresh tokens 14 days, auth codes 10 minutes,
// personal tokens 1 year, no scopes configured, PKCE required for
// public clients, refresh-token reuse revokes the family after a
// 10-second grace window, token routes rate-limited to 60/min.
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
| `pkce_mode` | `PASSPORT_PKCE_MODE` | `"public"` | When PKCE is required: `"public"` (public clients only), `"all"` (every client), `"off"` (never — only for a trusted first-party client that cannot do PKCE) |
| `refresh_reuse_grace_seconds` | `PASSPORT_REFRESH_REUSE_GRACE_SECONDS` | `10` | How long a rotated refresh token may still be replayed (for a client that retried and missed the new pair) before reuse revokes the family |
| `refresh_reuse_revokes_family` | `PASSPORT_REFRESH_REUSE_REVOKES_FAMILY` | `true` | Reusing a rotated refresh token revokes the whole token family. Set `false` to only reject the reuse (weaker — a stolen token stays usable until it expires) |
| `token_rate_limit_per_minute` | `PASSPORT_TOKEN_RATE_LIMIT_PER_MINUTE` | `60` | Requests per minute on the token, revoke, and introspect routes. `0` disables the limit (not recommended) |
| `issuer` | `PASSPORT_ISSUER` | `"http://localhost:8000"` | The `iss` of ID tokens and JWT access tokens. Set it to the app's base URL in production, or clients will reject the tokens |
| `jwt_private_key_pem` | `PASSPORT_JWT_PRIVATE_KEY_PEM` | `""` | The RSA private key (PKCS#8 PEM) that signs ID tokens and JWT access tokens. Empty means an ephemeral key is generated at first use — it rotates on every restart, so set a real key in production |
| `jwt_additional_public_keys_pem` | `PASSPORT_JWT_ADDITIONAL_PUBLIC_KEYS_PEM` | `""` | Extra public keys (SPKI PEM) published in the JWKS for verification during a key rotation — a JSON array of PEM strings, or PEM blocks concatenated. See [Signing key rotation](#signing-key-rotation) |
| `secret_encryption_key` | `PASSPORT_SECRET_ENCRYPTION_KEY` | `""` | A 32-byte base64 key. When set, new client secrets are stored AES-256-GCM-encrypted (instead of SHA-256-hashed) so `client_secret_jwt` can use the raw secret. See [JWT client authentication](#jwt-client-authentication-rfc-7523) |
| `default_scopes` | `PASSPORT_DEFAULT_SCOPES` | `""` | Scopes granted when a token request asks for none, comma- or space-separated. See [Wildcard and default scopes](#wildcard-and-default-scopes) |
| `jwt_public_key_pem` | `PASSPORT_JWT_PUBLIC_KEY_PEM` | `""` | The RSA public key (SPKI PEM) for the JWKS. Empty means it is derived from the private key; set it alone for a verify-only deployment |
| `access_token_format` | `PASSPORT_ACCESS_TOKEN_FORMAT` | `"opaque"` | `"opaque"` (random strings) or `"jwt"` (RS256 JWTs). Switching formats does not invalidate tokens already issued |
| `device_code_minutes` | `PASSPORT_DEVICE_CODE_MINUTES` | `10` | How long a device code pair lives |
| `device_verification_uri` | `PASSPORT_DEVICE_VERIFICATION_URI` | `"{prefix}/device"` | The verification URI shown to the user in a device flow. `{prefix}` is the package prefix; set a full URL in production |
| `par_request_seconds` | `PASSPORT_PAR_REQUEST_SECONDS` | `60` | How long a pushed authorization request lives, in seconds |
| `subject_type` | `PASSPORT_SUBJECT_TYPE` | `"public"` | `"public"` (the user id is the `sub`) or `"pairwise"` (a per-sector hash — see below) |
| `scope_descriptions` | `PASSPORT_SCOPE_DESCRIPTIONS` | `""` | `scope=description` pairs, comma-separated, for the consent page (see below) |
| `allowed_resources` | `PASSPORT_ALLOWED_RESOURCES` | `""` | The resource indicators (RFC 8707) the server serves, comma-separated. Empty means the server serves no resource and any `resource` parameter is rejected with `invalid_target` |
| `registration_requires_token` | `PASSPORT_REGISTRATION_REQUIRES_TOKEN` | `false` | When `true`, dynamic registration requires a bearer token from `registration_token` |
| `registration_token` | `PASSPORT_REGISTRATION_TOKEN` | `""` | The bearer token that gates dynamic registration when `registration_requires_token` is on |
| `admin_api` | `PASSPORT_ADMIN_API` | `false` | Enable the admin JSON API (it also needs `admin_token`) |
| `admin_token` | `PASSPORT_ADMIN_TOKEN` | `""` | The bearer token for the admin API. When the flag is on but no token is set, the API stays disabled and a warning is logged |

## Usage

Create a client:

```console
$ laravel passport:client --name "My App" --redirect https://app.example/callback
Client ID: 1
Client secret: hidden (pass --show-secret to print it)
```

The secret is shown only with `--show-secret` — it is never stored
in plaintext: with no encryption key it is stored as a SHA-256 hash,
with `secret_encryption_key` set it is stored AES-256-GCM-encrypted
(see below). A client that only ever uses the client-credentials
grant needs no redirect URIs at all — pass an empty list. Public
clients (no secret, PKCE instead) are created with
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
    // A client-credentials token has no user: never read it as
    // user 0. Match on `user_id` — `Some(id)` is a user token,
    // `None` is a client token.
    match token.user_id {
        Some(id) => format!("user {id}"),
        None => format!("client {}", token.client_id),
    }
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

## Rich features

### JWT infrastructure and the JWKS

ID tokens and JWT access tokens are RS256 JWTs, signed with an RSA-2048
key. Configure the key with `jwt_private_key_pem`
(`PASSPORT_JWT_PRIVATE_KEY_PEM`, PKCS#8 PEM); the public key is
derived from it and published as a JWKS at
`GET /.well-known/jwks.json`, with a `kid` that is the RFC 7638
thumbprint of the key. With no key configured, an ephemeral keypair
is generated lazily on first use and a warning is logged — fine for
development, useless in production, because the key rotates on every
restart and every token issued before the restart stops verifying.

```console
$ openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out passport.pem
$ PASSPORT_JWT_PRIVATE_KEY_PEM="$(cat passport.pem)" laravel dev
```

Caveat: only RSA is supported. A client that signs DPoP proofs with
an EC key is rejected (see DPoP below).

### Signing key rotation

The service holds a key store, not a single key: every key has a
`kid`, new tokens are signed with the newest key, and the JWKS
publishes every active public key, so a token signed with an old
key keeps verifying until that key is retired.

```rust
let kid = passport.add_signing_key(&new_private_pem).await?; // becomes the signing key
let kid = passport.current_signing_kid().await;              // the newest key's kid
passport.retire_signing_key(&old_kid).await?;                // false if it is the only key
```

Rotation procedure: (a) generate a new key, (b) add it — it
becomes the signing key at once, (c) wait until every token signed
with the old key has expired (access tokens 60 minutes, ID tokens
short-lived; refresh tokens are never re-signed, so they do not
block a rotation), (d) retire the old key — it leaves the JWKS.
For a deployment that cannot call `add_signing_key` at runtime,
`jwt_additional_public_keys_pem` (`PASSPORT_JWT_ADDITIONAL_PUBLIC_KEYS_PEM`)
publishes extra public keys for verification during a rotation:
a JSON array of PEM strings, or PEM blocks concatenated. With only
one key and it ephemeral, a warning is logged at first use.

### OpenID Connect

Request the `openid` scope and the authorization-code exchange (and
every refresh after it) returns an `id_token` alongside the access
token: an RS256 JWT with `iss` (the `issuer` config — set it to the
app's base URL), `sub` (the user id, as a string), `aud` (the client
id), `exp`, `iat`, `auth_time` (when the user authenticated), and
`nonce` (only when the authorize request supplied one, which is
stored on the code row). `openid` is always a valid scope, even when
it is not in the configured scope list — it is a protocol scope, not
a resource permission, so a client's `allowed_scopes` never restricts
it.

UserInfo (`GET` and `POST /oauth/userinfo`, bearer token) returns at
least `sub`. The framework's user exposes only an id, so profile
claims come from an app hook:

```rust
use rupirate_passport::Passport;

let passport = Passport::new(config).with_userinfo_claims(|user_id| async move {
    // Load the user from your own store and return its profile claims.
    serde_json::json!({ "name": "Ada Lovelace", "email": "ada@example.com" })
});
```

The hook's object is merged under the server's `sub` — a hook that
returns a forged `sub` is overridden. Without a hook, UserInfo
returns only `sub`. Discovery is at
`GET /.well-known/openid-configuration` (issuer, endpoints, JWKS URI,
supported scopes, response types, grant types — including the device
grant — signing algorithms, claims, and PKCE methods; no registration
endpoint).

Caveat: the `auth_time`/`nonce` of a refreshed ID token come from the
access token being rotated; a token issued before the OIDC migration
has neither, so its refreshed ID tokens omit them.

### JWT access tokens (opt-in)

Set `access_token_format = "jwt"` (`PASSPORT_ACCESS_TOKEN_FORMAT`)
and access tokens become RS256 JWTs with `iss`, `sub` (the user id,
or `null` for client-credentials tokens), `client_id`, `scope`
(space-delimited), `exp`, `iat`, and `jti`. The row is still written
to `oauth_access_tokens` — the `jti` is the row id — so revocation
works exactly as for opaque tokens: a revoked JWT is rejected, and
`validate_token` verifies the signature first, then checks the row.
Opaque remains the default, and validation accepts both shapes
regardless of the setting, so switching formats does not invalidate
tokens already issued. Refresh tokens stay opaque either way.

Caveat: a JWT access token is verifiable offline (anyone with the
JWKS can check the signature), but it is still only *valid* while its
row is unrevoked — a resource server that verifies the signature
without checking revocation (or introspection) will accept a revoked
token until it expires.

### Client management and per-client config

Clients are manageable, not just creatable:

```rust
let clients = passport.list_clients(user_id).await?; // all of one user's clients
let client = passport
    .update_client(id, Some("Renamed".into()), Some(vec!["https://new.example/callback".into()]))
    .await?;
let secret = passport.rotate_client_secret(id).await?; // shown once; the old secret dies at once
```

`create_client_with_options` / `create_public_client_with_options`
take a `ClientOptions` — `access_token_minutes`,
`refresh_token_minutes`, `allowed_scopes`, and `skip_consent` — all
optional, `None` meaning "follow the server default". Token issuance uses the client's
lifetimes when set, else the server-wide config (personal tokens
always use the server-wide personal lifetime). `allowed_scopes`
narrows what the client may request, on top of the global list:
the global list is the ceiling, the client's list is the floor.
`update_client_options` replaces a client's config (`None` resets a
field to the server default).

Caveat: rotating a secret does not invalidate outstanding tokens —
only the secret stops working. To kill a client's tokens, revoke the
client (which deletes them) or revoke the tokens.

### Device authorization grant (RFC 8628)

For input-constrained devices (a TV, a CLI, a printer): the device
asks for a code pair, the user approves it in a browser, the device
polls for tokens.

```http
POST /oauth/device/code
Content-Type: application/x-www-form-urlencoded

client_id=1&client_secret=…&scope=read
```

```json
{
  "device_code": "…",
  "user_code": "WDJB-MJHT",
  "verification_uri": "/oauth/device",
  "verification_uri_complete": "/oauth/device?user_code=WDJB-MJHT",
  "expires_in": 600,
  "interval": 5
}
```

The user opens the verification URI (or the complete one, which
pre-fills the code), signs in, and allows or denies the request.
The device polls `POST /oauth/token` with
`grant_type=urn:ietf:params:oauth:grant-type:device_code` and the
`device_code`, and gets `authorization_pending` while waiting,
`slow_down` when it polls faster than its interval (the stored
interval grows by 5 seconds each time), `expired_token`,
`access_denied`, or the token pair once approved. The user code is 8
characters from an alphabet with no `0`/`O` or `1`/`I`, shown as
`XXXX-XXXX`; typing it is case- and dash-insensitive. Only hashes of
the codes are stored. Config: `device_code_minutes` (default 10),
`device_verification_uri` (default `{prefix}/device`).

Caveat: the verification page is the package's own page. If your app
serves the page itself, set `device_verification_uri` to its URL and
implement the approve/deny calls against
`Passport::approve_device_code` yourself.

### Pushed authorization requests (RFC 9126)

A client pushes its authorize parameters to the server and gets a
`request_uri` back, instead of sending them through the browser
(where they sit in logs and history):

```http
POST /oauth/par
Content-Type: application/x-www-form-urlencoded

client_id=1&client_secret=…&redirect_uri=https%3A%2F%2Fapp.example%2Fcallback
&response_type=code&scope=read&state=xyz
&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256
```

```json
{ "request_uri": "urn:ietf:params:oauth:request_uri:…", "expires_in": 60 }
```

The user is then sent to
`/oauth/authorize?request_uri=urn:ietf:params:oauth:request_uri:…`,
which resolves the stored request and proceeds exactly as a normal
authorize (PKCE and OIDC nonce included). The parameters are validated
at push time — redirect URI, `response_type=code`, per-client scopes,
PKCE rules — so a bad request fails before the user is involved. The
request is single-use (deleted when resolved) and expires after
`par_request_seconds` (default 60, in seconds). Only the hash of the
URI's random part is stored. The endpoint is advertised in the
discovery document as `pushed_authorization_request_endpoint`.

Caveat: a `request_uri` that is unknown, expired, or already used
answers a plain 400 — there is no safe redirect to send the user to,
because the redirect URI itself was in the lost request.

### DPoP — sender-constrained tokens (RFC 9449)

A client that proves possession of a key gets tokens bound to that
key, so a stolen token alone is unusable. The client sends a DPoP
proof — a JWT in the `DPoP` header, signed by its key, carrying the
public key in its header (`jwk`), the method (`htm`) and URL (`htu`)
it is for, a creation time (`iat`), and a unique id (`jti`) — with
every token request. When the proof validates, the issued access
token is bound to the proof's RFC 7638 thumbprint: `cnf.jkt` on the
token row, `token_type: DPoP` in the response, `cnf` in
introspection, and `cnf` inside JWT access tokens. The token
endpoint answers `invalid_dpop_proof` for a bad proof, before the
grant is attempted.

```rust
// A programmatic client validates its proof, then passes it to the grant.
let proof = passport
    .validate_dpop_proof(header, "POST", "https://auth.example.com/oauth/token", None)
    .await?;
let pair = passport
    .exchange_code_with_dpop(code, &client, Some(redirect_uri), Some(verifier), Some(&proof))
    .await?;
```

A DPoP-bound token refreshes only with a proof for the same key
(RFC 9449 §5) — a stolen refresh token alone cannot mint a new pair.
The `*_with_dpop` grant methods take an already-validated proof;
the existing grant methods delegate with none, so no signature
changed.

Resource access uses `require_passport_dpop`, attached INSTEAD of
the bearer middleware (not after it — a DPoP client sends
`Authorization: DPoP <token>`, not `Bearer`, and the bearer
middleware would reject the request before the proof is checked):

```rust
route
    .get("/api/notes", notes)
    .middleware(require_passport_dpop);
```

It requires a bound token, a fresh proof whose `ath` is the hash of
the token, and a proof key matching the token's `cnf.jkt`. Failures
are 401 with `invalid_dpop_proof` in `WWW-Authenticate`. A bound
token presented as `Bearer` is rejected by the bearer middleware too.

Both RS256 and ES256 (P-256) proofs are accepted; the thumbprint
for an EC key is the RFC 7638 thumbprint of its JWK (`crv`, `kty`,
`x`, `y`). The authorization code can be bound to a key with the
`dpop_jkt` authorize parameter (RFC 9449 §10): the code carries the
thumbprint, and the exchange must present a proof for that same key
or it fails with `invalid_dpop_proof`. The server issues
`DPoP-Nonce` values (RFC 9449 §8): an `invalid_dpop_proof` answer
and a 401 from the DPoP middleware carry a `DPoP-Nonce` header, and
the next proof must include that nonce as its `nonce` claim —
nonces are single-use and live 300 seconds. A proof without a nonce
is still accepted when the server has not sent one.

Caveats, all deliberate and documented in `src/dpop.rs`:
- `ath` is the hash of the *access token*, checked on resource
  access only (RFC 9449 §4.2, §4.3 check 12) — verified against
  the RFC text. It is not the hash of the authorization code, and
  it is not checked at the token endpoint.


### Authorization-server metadata (RFC 8414)

`GET /.well-known/oauth-authorization-server` (app root, next to
the OIDC discovery document) returns the issuer, the
authorization/token/revocation/introspection/userinfo endpoints,
the JWKS URI, the registration endpoint, the supported scopes,
`response_types_supported: ["code"]`, the grant types the server
actually implements, the token endpoint auth methods, and
`code_challenge_methods_supported: ["S256"]`. The lists always
advertise exactly what is implemented — no more, no less: the
deprecated grants and the blocked SAML2 grant are absent, and
`tls_client_auth` appears only if mTLS ever ships.

### Token exchange (RFC 8693)

`POST /oauth/token` with
`grant_type=urn:ietf:params:oauth:grant-type:token-exchange`
exchanges a live access token (`subject_token` +
`subject_token_type=urn:ietf:params:oauth:token-type:access_token`)
for a new pair bound to the same user and client. `scope` must be
a subset of the subject's scopes; `requested_token_type` may only
be the access-token type (`unsupported_token_type` otherwise); an
optional `actor_token` (same type) is recorded as the actor chain
(`act` claim in JWT access tokens, `act` in introspection). A
DPoP-bound subject token exchanges only with a valid DPoP proof
for the same key. Caveat: the subject must be an access token —
refresh tokens and ID tokens are not accepted as subjects.

### JWT client authentication (RFC 7523)

The token, revocation, introspection, PAR, and device-code
endpoints accept `client_assertion_type=urn:ietf:params:oauth:client-assertion-type:jwt-bearer`
+ `client_assertion=<JWT>` instead of a client secret. The
assertion's `iss`/`sub` are the client id, `aud` is the token
endpoint URL (the full URL or the path), `exp` is at most 5 minutes
out, and `jti` is single-use (replays are rejected).
`private_key_jwt` verifies RS256/ES256 against the client's
registered public key — set it with
`Passport::set_client_jwks(id, jwks_uri, jwks)` (an inline JWKS
document, or a `jwks_uri` the server fetches). `client_secret_jwt`
verifies HS256 with the client's raw secret as the HMAC key — but
only when secrets are stored encrypted. Set a 32-byte base64
`secret_encryption_key` (`PASSPORT_SECRET_ENCRYPTION_KEY`) and new
client secrets are stored AES-256-GCM-encrypted (a fresh random
nonce per secret, stored alongside the ciphertext) instead of
SHA-256-hashed, so the server can decrypt the secret and use it as
the HMAC key, exactly as the standard requires:

```console
$ openssl rand -base64 32
$ PASSPORT_SECRET_ENCRYPTION_KEY="<that output>" laravel dev
```

Without the key, `client_secret_jwt` is rejected with a clear
error and is not advertised in discovery or metadata — it is never
advertised-but-broken. Secrets hashed before the key was set stay
hashed and keep working for `client_secret_basic` /
`client_secret_post`; rotate the secret after enabling encryption
and it is stored encrypted. Caveat: the encryption key is load-
bearing — keep it secret and back it up. Losing it means every
encrypted secret is undecryptable and must be rotated (and
`client_secret_jwt` stops working for those clients until it is).

### JWT-secured authorization requests (RFC 9101)

`GET /oauth/authorize?request=<JWT>` carries the authorize
parameters as a signed JWT (RS256/ES256 against the client's
registered key, or HS256 with the client secret — the same key
rules as JWT client auth). The server validates the signature,
`iss`/`aud` (this server)/`exp`, and that the `client_id` claim
matches `iss`, then proceeds exactly as a normal authorize
request. `request_uri` is supported ONLY for PAR values this
server issued (`urn:ietf:params:oauth:request_uri:…`) — the server
deliberately never fetches client-hosted URLs. Mixing `request`
with plain query parameters is rejected.

### Rich authorization requests (RFC 9396)

An `authorization_details` parameter (a JSON array) is accepted on
the authorize request, on PAR, and on token requests (code
exchange, refresh, token exchange, device). Each element must be an
object with a string `type`; any well-formed type is accepted —
this is a generic server, the app defines its types. The details
are stored on the auth code / access token row and returned in
introspection (`authorization_details`) and in the token response
when the grant carries them. Caveat: the server validates shape,
not type semantics — it does not know what a `payment_initiation`
means, only that it is well-formed.

### RP-initiated logout + front/back-channel logout (OIDC)

`GET /oauth/logout?id_token_hint=…&post_logout_redirect_uri=…&state=…`
validates the hint (signature, issuer, audience, expiry — it must
be an ID token this server issued), revokes the user's tokens for
that client, and then redirects to the `post_logout_redirect_uri`
with `state` when that URI is registered for the client, or shows
a logged-out page otherwise. An unregistered redirect URI never
gets a redirect. Set the URIs with
`Passport::set_client_logout_uris(id, frontchannel, backchannel, post_logout_redirect_uris)`.
Back-channel: on logout the server POSTs a signed `logout_token`
(`iss`, `sub`, `aud=client_id`, `iat`, `jti`, the
backchannel-logout event, `sid` when available) to each registered
`backchannel_logout_uri` — best-effort, 5-second timeout, failures
logged, never fatal. Front-channel: the logged-out page renders a
hidden iframe per registered `frontchannel_logout_uri` (with `iss`
and `sid` query parameters). Discovery advertises
`end_session_endpoint`.

### Dynamic client registration (RFC 7591/7592)

`POST /oauth/register` (public — no initial access token required)
accepts `client_name`, `redirect_uris`, `grant_types`,
`response_types`, `scope`, `token_endpoint_auth_method`, `jwks_uri`,
`jwks`, `sector_identifier_uri`, and the logout URIs, and returns
`client_id`, `client_secret` (confidential clients only, shown
once), `client_id_issued_at`, `client_secret_expires_at: 0`, a
`registration_access_token`, and a `registration_client_uri`.
`GET/PUT/DELETE /oauth/register/{client_id}` with the registration
access token as a bearer token read, update (redirect URIs and auth
method are validated), or delete the client (revoking it and its
tokens). Registration tokens are random and stored hashed. Caveat:
a public registry lets anyone create clients — apps that need a
gated registry should put the route behind their own check or set
`registration_requires_token` to require a bearer token from
config.

### Session management + step-up auth (OIDC)

`GET /oauth/check_session` is the session-management iframe (OIDC
Session Management §2): an RP embeds it and posts
`"<client_id> <session_state>"` to it; it replies
`"<client_id> changed"` or `"<client_id> unchanged"`. The session
state is `hex(SHA-256(client_id + " " + origin + " " + opbs))`,
where `opbs` is a browser-state value in the session — the same
value the authorize response returns as `session_state`, so the RP
computes it the same way. Caveat: this server's formula omits the
RP salt from the OIDC formula — the value the RP computes and the
value the iframe computes agree, but an RP that hashes in a salt
will always see `changed`.

The authorize request takes `prompt`, `max_age`, and `acr_values`:
- `prompt=none` returns `login_required` / `consent_required` /
  `interaction_required` as an error redirect instead of showing a
  page when the user is not already authenticated/consented.
- `prompt=login` forces re-authentication: the user is redirected
  to the login URL. The app's login must honour the freshness
  marker — this server cannot verify the app re-authenticated the
  user, it can only send them there.
- `prompt=consent` forces the consent screen even when consent was
  remembered (see below).
- `prompt=select_account` redirects to the login URL with
  `?select_account=1` — the app provides the account chooser.
- `max_age` requires the user's `auth_time` to be within that many
  seconds, else the user is sent to re-authenticate at the login
  URL (`login_required` is the `prompt=none` error for the same
  condition).
- `acr_values` is accepted, recorded on the code/token, and the
  satisfied `acr` is returned in the ID token. The app supplies the
  user's `acr`/`amr` through `Passport::with_auth_context_claims`
  (a hook returning `{"acr": …, "amr": […]}`) — with no hook the
  `acr` is absent and `amr` is empty.

### Pairwise subject identifiers (OIDC)

`subject_type` (`PASSPORT_SUBJECT_TYPE`, default `"public"`).
With `"pairwise"`, `sub` is
`base64url(SHA-256(issuer + "|" + sector + "|" + user_id))`, where
the sector is the client's `sector_identifier_uri` when set
(`Passport::set_client_sector_identifier`), else the host of the
client's first redirect URI. The same user gets a different `sub`
per sector and the same `sub` for all clients in one sector;
UserInfo's `sub` matches the ID token's `sub` for the same client.
Discovery advertises `subject_types_supported` as configured.

### Scope descriptions + per-scope consent + remember-consent

`scope_descriptions` (`PASSPORT_SCOPE_DESCRIPTIONS`, e.g.
`read=Read your data,write=Modify your data`) lists each requested
scope with its description and a checkbox on the consent page; the
user may uncheck scopes, and the issued code/token carries only
the consented scopes (the `scope` in the token response is what
was actually granted). Remembered consent lives in
`oauth_consents`: when the same user authorizes the same client
for a subset of previously consented scopes, the screen is skipped
(unless `prompt=consent`); `Passport::revoke_consent(user_id,
client_id)` — or `POST /oauth/consent/revoke` behind session auth
— makes the next authorization show the screen again.

### Resource indicators (RFC 8707)

A `resource` parameter (repeatable) is accepted on authorize, PAR,
and token requests, validated against `allowed_resources`
(`PASSPORT_ALLOWED_RESOURCES`, comma-separated). The audience is
stored on the access token row, appears as `aud` in JWT access
tokens and in introspection, and is enforced at validation for
opaque tokens (a token presented for a different resource is
rejected). Caveat: when no resources are configured, the parameter
is rejected with `invalid_target` — the server serves no resource,
so it cannot bind a token to one. That is the default.

### Persistent audit trail

Every significant event writes a row to `oauth_audit_log`
(`occurred_at`, `event`, `client_id`, `user_id`, `ip`, `details` as
JSON): token issuance, refresh, revocation, client creation and
secret rotation, refresh-reuse detection, failed client auth, DPoP
failures, consent changes, logout, device approval/denial, and PAR
creation. The existing `log::` lines stay. Read it with
`Passport::list_audit_events(filter, limit)` (filter by
client/user/event) or `passport:audit`. Audit rows are never purged.

### Admin API + token usage analytics

A small JSON API under `/oauth/admin/`, gated by `admin_api`
(`PASSPORT_ADMIN_API`, default `false`) AND a bearer admin token
from `admin_token` (`PASSPORT_ADMIN_TOKEN`, default `""`). When the
flag is on but no token is set, the API stays disabled and a
warning is logged. Unauthenticated calls answer 404 — the API's
existence is not advertised. Endpoints: `GET /admin/clients`
(paginated), `GET /admin/tokens?client_id=&user_id=` (paginated,
with expiry/revocation state), `GET /admin/stats` (tokens issued
in the last 24h, active access/refresh tokens, revocations in the
last 24h, top 10 clients by tokens issued, device-code approvals),
`GET /admin/audit` (paginated audit rows, same filters as the
service method). This is a JSON API, not an HTML dashboard.

### FAPI 2.0 readiness + JARM

Authorize with `response_mode=jwt` (or `query.jwt`,
`form_post.jwt`, `fragment.jwt`) returns a signed RS256 JWT
(`iss`, `aud`, `exp`, and the response parameters — `code`/`state`,
or `error`/`error_description` — as claims) instead of query
parameters; for `query.jwt` and `form_post.jwt` the JWT travels in
the respective channel (as the `response` parameter).

What this crate now satisfies, requirement by requirement:
- Pushed authorization requests (PAR, RFC 9126) — yes.
- PKCE S256, mandatory for public clients — yes.
- DPoP sender-constrained tokens, RS256 + ES256 — yes.
- RFC 8414 authorization-server metadata — yes.
- JWT client authentication (`private_key_jwt`, `client_secret_jwt`) — yes.
- JWT-secured authorization responses (JARM) — yes.
- No implicit grant, no password grant — yes, both stay out.
- Rich authorization requests (RAR) and resource indicators — yes
  (beyond FAPI 2.0's baseline).

What it still does not satisfy — do not claim full FAPI 2.0
compliance on the strength of this list:
- **mTLS** (certificate-bound access tokens, `tls_client_auth`) —
  blocked by the framework; see above. FAPI 2.0's security profile
  expects sender-constraining by mTLS or DPoP; this crate has
  DPoP only.
- **No independent security review.** The hardening pass was the
  author's own red-team review, and this tier was verified by the
  same author. FAPI compliance is also a matter of deployment
  (TLS, key management, client registration policy), not just
  code — this crate is a library, and the app around it decides
  most of that.

### CIBA (OIDC Client Initiated Backchannel Authentication)

`POST /oauth/bc-authorize` (client authenticated) accepts `scope`,
`client_notification_token`, `client_notification_endpoint`,
`acr_values`, `login_hint`, `binding_message`, `user_code`, and
`requested_expiry`, and returns `auth_req_id`, `expires_in`
(600 by default, at most 600), and `interval` (5). The client then
polls `POST /oauth/token` with
`grant_type=urn:openid:params:grant-type:ciba` + `auth_req_id`.
The out-of-band user authentication is app-provided through
`Passport::with_ciba_authenticator` — a callback that receives the
request (`login_hint`, `binding_message`, `scope`, …) and returns
`Approve(user_id)` / `Deny` / `Pending`. With no hook, every
request stays pending until it expires — the server never invents
an approval. When the app approves, the poll returns the token pair
(with an ID token when `openid` was requested). When the app
approves or denies, the server POSTs a signed notification JWT to
the client's notification endpoint (best-effort, 5-second timeout,
failures logged) — the JWT echoes the `client_notification_token`
so the client can tell the notification came from the server it
registered with. Caveat: this is the protocol plus the hook, not a
user flow — the app owns the out-of-band authentication entirely
(push notification, authenticator app, call centre, whatever it
is).

### User validator hook

The framework's user exposes only an id, and the `Authenticate`
middleware only guards the authorize page — it does not cover
refresh, token exchange, or introspection, where a token minted
for a user who was since deleted or suspended would keep working.
Close that gap with a hook:

```rust
let passport = Passport::new(config).with_user_validator(|user_id| async move {
    // Return true only if the user still exists and is not suspended.
    user_store::is_active(user_id).await
});
```

The hook is consulted before a code is issued at authorize, before
a refresh mints a new pair (a rejected user gets `invalid_grant`),
before a token exchange, before device and CIBA approvals mint
tokens, and at introspection (a rejected user makes the token
report `active: false`). Without a hook, nothing is checked and
everything behaves as before.

### Skip consent (first-party clients only)

A per-client `skip_consent` flag — the authorize step skips the
consent screen for that client (the user must still be
authenticated). Set it in `ClientOptions` at creation, with
`Passport::set_client_skip_consent(id, true)`, or through
`update_client_options`. Only for first-party apps you control and
trust: a third-party client with this flag is a security hole,
because the user never sees what scopes it is asking for.

### User-facing token management (session auth)

Behind the framework's `Authenticate` middleware, under the package
prefix — a JSON API the app builds its own settings UI on top of,
no client credentials needed:

- `GET /oauth/tokens` — the current user's live tokens
  (`id`, `client_id`, `client_name`, `name`, `scopes`,
  `expires_at`) and authorized clients.
- `POST /oauth/tokens/{id}/revoke` — revoke one of the current
  user's tokens (404 for another user's token id).
- `GET /oauth/authorized-apps` — the clients the user has
  authorized, with scopes granted and when.
- `POST /oauth/authorized-apps/{client_id}/revoke` — revoke all
  of the user's tokens for that client and forget its remembered
  consent.

Service methods: `list_user_tokens(user_id)`,
`revoke_user_token(user_id, token_id)`,
`list_authorized_clients(user_id)`, `revoke_authorized_app(user_id, client_id)`.
Caveat: there is no `last_used` in the listing — the server does
not record token use.

### `acting_as` — a test helper

`Passport::acting_as(user_id, scopes)` issues a real access token
for the given user and scopes (personal-access lifetime, no
refresh token) without running the authorize flow, ready for an
`Authorization: Bearer` header in an app test:

```rust
let token = passport.acting_as(7, &["notes.read"]).await?;
let response = app
    .get("/api/notes")
    .header("authorization", format!("Bearer {token}"))
    .await;
response.assert_ok();
```

A token with the wrong scope is rejected by
`require_passport_scope` with 403, exactly as a real token would
be. This is a test helper — it bypasses authorization on purpose,
so never expose it as a route.

### `iss` in authorization responses (RFC 9207)

The redirect back to the client after a successful authorize, and
every error redirect, carries `iss=<issuer>` — the issuer URL from
config — so a client that talks to two issuers can tell which one
answered, which prevents mix-up attacks. Discovery already
advertised `authorization_response_iss_parameter_supported`; it is
now actually true.

### Wildcard and default scopes

A scope ending in `.*` matches any scope in that namespace:
`notes.*` satisfies a `notes.read` requirement but not
`billing.read`, and a bare `*` matches everything. The matching
applies both when a token is checked against a requirement and
when scopes are validated — requesting `notes.read` is allowed
when the client is allowed `notes.*`.

`default_scopes` (`PASSPORT_DEFAULT_SCOPES`, default `""`) is
granted when a token request asks for no scope at all, instead of
granting none. It applies to the client-credentials and device
grants; token exchange is excluded — an empty scope there means
"inherit the subject token's scopes".

### Verify-only feature for resource servers

A resource server that only validates tokens can depend on the
crate with no server code, no database, and no framework:

```toml
[dependencies]
rupirate-passport = { path = "../rupirate/rupirate-passport", default-features = false, features = ["verify-only"] }
```

```rust
use rupirate_passport::verify::JwtVerifier;

let verifier = JwtVerifier::from_jwks_url("https://auth.example/.well-known/jwks.json")?
    .with_issuer("https://auth.example")
    .with_audience("my-api");
let claims = verifier.verify_access_token(&token)?; // iss, sub, client_id, scope, exp, iat, jti
```

`JwtVerifier` verifies RS256 signatures (the `kid`-matched key
first, then every key in the JWKS), `iss`, `aud`, and `exp`, and
`IntrospectionClient` POSTs to the introspection endpoint when
the server needs to be asked. Caveat: JWKS verification is
offline — it does not check revocation, so a revoked token still
verifies until it expires. Use introspection when revocation
matters. The server-only dependencies (`laravel-rust`, `aes-gcm`,
`rsa`, `hex`, `sha2`) are optional and are not pulled in by this
feature.

## Commands

| Command | What it does |
|---|---|
| `passport:client --name … --redirect … [--personal] [--user …] [--show-secret]` | Create a client (the secret prints only with `--show-secret`) |
| `passport:token --user … --client … --name … [--scope …] [--show-token]` | Create a personal access token (the token prints only with `--show-token`) |
| `passport:purge` | Delete expired auth codes and expired or revoked tokens |
| `passport:audit` | Print the 20 most recent audit events |

## Security

### Transport and deployment

- **Serve the authorize and token endpoints over TLS, always.**
  Bearer tokens and authorization codes are secrets in transit; on
  plain HTTP they are readable by anyone on the path. Redirect URIs
  must be `https`, except `http` on `localhost` / `127.0.0.1` for
  local development — anything else is rejected at client creation
  and at the authorize step.
- **Keep the token routes rate-limited.** The default is 60 requests
  per minute per client IP on `/oauth/token`, `/oauth/revoke`, and
  `/oauth/introspect`. Lower it if you see credential-stuffing; set
  `token_rate_limit_per_minute = 0` only behind your own limiter.
- **Run `passport:purge` on a schedule** (daily is enough). It
  deletes expired auth codes and expired or revoked tokens. A
  revoked refresh token is kept until it expires — it is the tripwire
  that detects reuse (below) — so purge never deletes a revoked
  refresh token early. An access token is deleted only once no live
  refresh token references it, for the same reason.
- **Audit logging.** Token issuance, rotation, revocation, and reuse
  are logged through the `log` crate (the framework bridges it to
  `tracing`). Never log a token, code, or secret value yourself —
  only hashes are stored, and `TokenPair` redacts its fields in
  `Debug` output, so a stray `{:?}` cannot leak a live token.

### How the server defends itself

- **Refresh-token reuse revokes the family.** Every refresh token
  belongs to a family. Rotating a token revokes the old one and
  records which token replaced it. Presenting an already-rotated
  refresh token is treated as a compromise: after a short grace
  window (default 10 seconds, for a client that retried and missed
  the new pair), the whole family is revoked — the attacker's rotated
  pair included. The grace window does not return the already-issued
  pair (only its hash is stored, so the plaintext is unrecoverable);
  instead it rotates from the successor token, so a legitimate retry
  still gets a working pair. An explicit revocation (logout) does
  **not** cascade to the family — only reuse does.
- **A failed exchange does not burn the code.** Validation (client,
  redirect URI, PKCE, expiry) runs before the code is claimed, so a
  failed exchange leaves the code usable for a correct retry. The
  claim itself is a conditional update inside one transaction with
  the pair issuance, so two concurrent exchanges of one code cannot
  both succeed.
- **PKCE is mandatory for public clients.** A public client must
  send a `code_challenge` with `code_challenge_method=S256` at the
  authorize step; a missing challenge, `plain`, or an unknown method
  is refused. `plain` is rejected everywhere — it is only as strong
  as the verifier itself. Confidential clients may also be required
  to use PKCE by setting `pkce_mode = "all"`. Per-client opt-out is
  not offered: if a client cannot do PKCE, set `pkce_mode = "off"`
  for the whole server and accept the risk.
- **Revocation authenticates the client.** `POST /oauth/revoke`
  requires client credentials (HTTP Basic or the form fields) and a
  client may revoke only its own tokens. Without credentials it
  answers 401; revoking another client's token answers 200 and
  revokes nothing (no existence leak). Revoking a refresh token also
  revokes the access token issued with it.
- **The authorize request comes from the session, not the form.**
  The GET stashes the approved request (client, redirect URI,
  scopes, PKCE challenge, state) in the session; the POST reads it
  back and ignores the hidden form fields, so tampering with them
  cannot change which client or redirect the user approved.
- **Token responses are not cached.** Token and introspection
  responses carry `Cache-Control: no-store` (and `Pragma:
  no-cache`), so a proxy or browser cache cannot serve one client's
  tokens to another.
- **Storage errors are not echoed.** A database failure answers
  `server_error` with a fixed description; the detail is logged
  server-side only. Token, code, and secret lookups use
  constant-time comparison, and inputs are length-capped before
  hashing so an oversized value cannot be used to waste work.

### Registering the routes yourself

When `routes = false`, register the routes yourself — and mirror the
middleware the provider applies, or the protections above silently
drop away:

```rust
use laravel::auth::Authenticate;
use laravel::http::middleware::Throttle;
use rupirate_passport::{
    authorize_get, authorize_post, introspect, revoke, token,
};

// The authorize routes MUST run behind `Authenticate`: without it a
// guest reaches the consent screen.
route.get("/oauth/authorize", authorize_get).middleware(Authenticate);
route.post("/oauth/authorize", authorize_post).middleware(Authenticate);

// The token routes SHOULD be rate-limited.
route.post("/oauth/token", token).middleware(Throttle::per_minute(60));
route.post("/oauth/revoke", revoke).middleware(Throttle::per_minute(60));
route.post("/oauth/introspect", introspect).middleware(Throttle::per_minute(60));
```

The `Authenticate` middleware sends guests to the app's configured
login page; with no login page configured they get a 401 instead of
a redirect.

### What this server does not do

- **No password grant, by design.** Users sign in through the app's
  own login; Passport never sees a password.
- **No account suspension check.** Passport does not know whether an
  account was deleted or suspended. If that matters, check it in the
  app's `Authenticate` middleware or in a policy before issuing
  tokens — a revoked family is the only per-user kill switch here
  (`Passport::revoke_all_for_user`).
- **No per-client PKCE opt-out.** See above — the server-wide
  `pkce_mode` is the only switch.
- **No implicit grant, by design.** The implicit flow is
  deprecated (OAuth 2.1 removes it): tokens never travel in a
  redirect fragment. Use the authorization-code flow with PKCE.
- **No mTLS (RFC 8705) — blocked by the framework, not by choice.**
  `laravel-rust` 0.1.4 (axum) exposes only the socket address to
  handlers; there is no TLS peer-certificate extension to read, and
  the framework's own TLS config is server identity only. Without
  the peer certificate the server cannot authenticate a client by
  it, nor bind a token to it — and a header-based substitute would
  be forgeable, so no fake version is implemented. Documented in
  `src/mtls.rs`. `tls_client_auth` is never advertised.
- **No SAML2 bearer grant (RFC 7522) — blocked by the available
  crates, not by choice.** Parsing the assertion is possible, but
  no XML canonicalization (C14N) / XMLDSig crate exists in the
  registry this workspace builds from, and hand-rolled C14N risks
  accepting forgeries. An unverified assertion is worse than no
  grant, so no version is implemented. Documented in
  `src/saml.rs`. The grant URN is never advertised.
- **SQLite serialises writers.** The conditional-update claims that
  make rotation and code exchange atomic are proven by test on
  SQLite, but SQLite is not a parallelism test. Run the same flows
  against Postgres before relying on them under concurrent load.

## Notes

- **Authorization codes are single-use, but a failed exchange does
  not burn them.** Validation runs before the claim, so a failed
  exchange (wrong redirect URI, bad PKCE verifier, wrong client)
  leaves the code usable for a correct retry. A successful exchange
  revokes the code. **Refresh tokens rotate** the same way.
- **PKCE** is verified on exchange: only `S256` is accepted for
  public clients. `plain` and unknown methods are rejected.
- **Scopes are allow-listed.** A client may only ask for scopes in
  `scopes`; anything else is `invalid_scope`.
- **Introspection is client-scoped.** A token only answers to the
  client it was issued to; other clients get `active: false`.
- **The authorize screen requires a signed-in user.** The routes run
  behind the framework's `Authenticate` middleware, which
  re-validates the session (including its fingerprint) on every
  request — a session invalidated after login cannot authorize.
- **Personal access tokens are client-scoped too.** A
  personal-access client belongs to one user; it cannot mint tokens
  for another user.
- **Revoking a client revokes its tokens.** `revoke_client` deletes
  the client's tokens and codes as well as the client.
