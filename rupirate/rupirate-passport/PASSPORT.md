# Passport

Passport turns your Laravel Rust app into an OAuth2 authorization server. Other apps ask your users for permission to act on their behalf, and your app issues the tokens that let them do it. It also speaks OpenID Connect, so those apps can learn who signed in.

There are two sides to this. The first is delegated access: a third-party app wants to read a user's notes, post on their behalf, or call your API as them, but only with their permission and only within the scopes they approved. The second is machine access: your own services and scripts need a token without a user signing in. Passport covers both, with the same tokens and the same rules.

Say you run a notes app at auth.example.com. Another app at app.example wants to read a user's notes. That is the whole story of this crate. Server 1 is your notes app, the authorization server. Server 2 is the other app, the client. This guide uses those two servers for every example, so you can follow one story from start to finish.

## How it works

Four roles take part, and each has one job.

The user owns the data. The client is the app that wants access, Server 2. The authorization server is your app, Server 1: it checks who the user is, asks for their permission, and issues tokens. The resource server is your API: it checks the token on each request and serves the data.

The flow is always the same shape. The client sends the user to your authorize page. The user signs in and approves the scopes. Your server sends the user back with a code. The client swaps the code for tokens on its own server, never in the browser. Then it calls your API with the access token, and refreshes it when it expires.

Tokens are stored hashed, never in plaintext. An access token lasts 60 minutes by default. A refresh token lasts 14 days and gets a new pair without another sign-in. A personal access token lasts a year and is for scripts and tests, not for browsers.

## What it does not do

No password grant and no implicit grant, by design. Both are deprecated in OAuth 2.1, and both ask the client to handle a password or a token in a URL, which is exactly what the code flow avoids.

No mTLS. The framework exposes only the socket address to handlers, so there is no TLS peer certificate to read. No fake version is implemented.

No SAML2 bearer grant. No XML canonicalization or XMLDSig crate exists in the registry this workspace builds from, and hand-rolled canonicalization risks accepting forgeries.

No OIDC conformance claim. The suite needs a running server, and that check has not been run.

Introspection is client-scoped: a token only answers to the client it was issued to, unless that client is marked as a resource server. The server does not check the token's audience. A resource server must check `aud` and `scope` in the introspection response itself.

The full list, with the reasons, is in [DOCUMENTATION.md](DOCUMENTATION.md#what-it-does-not-do).

## Installation

Add the crate to your app:

```toml
[dependencies]
rupirate-passport = { path = "../rupirate/rupirate-passport" }
```

The crate is not on crates.io yet. Install from a local checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above. The path is relative to your app's `Cargo.toml`.

Register the provider:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_passport::PassportServiceProvider);
})
```

Then run the migrations once:

```console
$ laravel migrate
```

The package ships 18 migration files for 13 tables: `oauth_clients`, `oauth_access_tokens`, `oauth_refresh_tokens`, `oauth_auth_codes`, `oauth_device_codes`, `oauth_par_requests`, `oauth_dpop_jtis`, `oauth_dpop_nonces`, `oauth_client_assertion_jtis`, `oauth_consents`, `oauth_registration_tokens`, `oauth_ciba_requests`, and `oauth_audit_log`. The provider registers them, so you do not write a migration yourself.

## Configuration

Everything is set in code or in the environment. The defaults are sane: routes on, prefix `/oauth`, login at `/login`, access tokens 60 minutes, refresh tokens 14 days, auth codes 10 minutes, personal tokens 1 year, no scopes configured, PKCE required for public clients, refresh-token reuse revokes the family after a 10-second grace window.

Four settings you will change first in production:

- `issuer` (`PASSPORT_ISSUER`). Your app's base URL. It defaults to `http://localhost:8000`, which is only right on your own machine.
- `jwt_private_key_pem` (`PASSPORT_JWT_PRIVATE_KEY_PEM`). The RSA key that signs ID tokens and JWT access tokens. Generate one with `openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048`. The crate accepts PKCS#8 or PKCS#1. Without a key, an ephemeral key is generated at first use and rotates on every restart, which invalidates every token signed before the restart.
- `secret_encryption_key` (`PASSPORT_SECRET_ENCRYPTION_KEY`). A base64 32-byte key. Without it, client secrets are stored as SHA-256 hashes, and `client_secret_jwt` cannot work, because the server cannot recover the raw secret to check the signature. With it, new secrets are stored AES-256-GCM-encrypted.
- `registration_requires_token` (`PASSPORT_REGISTRATION_REQUIRES_TOKEN`). Dynamic registration is open to anyone by default. Set this to `true` and set `registration_token` before you ship, or anyone can register a client.

The full list of settings, with their env names and defaults, is in [DOCUMENTATION.md](DOCUMENTATION.md#configuration).

## Authorization Code Flow

This is the flow for a web app. Server 2 wants to read a user's notes, so it sends the user to Server 1, the user approves, and Server 2 swaps the code for tokens.

### Start the flow

Server 2 builds the authorize URL and redirects the user to it. It generates three values first and saves them in the session: `state`, `nonce`, and the PKCE `code_verifier`. It sends only the hash of the verifier, the `code_challenge`, with the authorize request.

```
https://auth.example.com/oauth/authorize
  ?response_type=code
  &client_id=1
  &redirect_uri=https://app.example/callback
  &scope=openid%20profile%20read
  &state=STATE_YOU_GENERATED
  &nonce=NONCE_YOU_GENERATED
  &code_challenge=CHALLENGE_FROM_ABOVE
  &code_challenge_method=S256
```

`state` stops CSRF: your app checks it matches on the way back. `nonce` goes into the ID token so your app can check it was not replayed. The `openid` scope is what gets you an ID token. `S256` is the only PKCE method for public clients.

The user lands on your login page, signs in, and sees the consent screen. The screen lists the scopes with a checkbox each, checked by default. When the user agrees, the server sends them back to your callback URL:

```
https://app.example/callback?code=AUTH_CODE&state=STATE_YOU_GENERATED
```

The code lives 10 minutes and works once.

### Handle the callback

Your callback handler checks the `state`, then swaps the code for tokens. The swap runs on your server, never in the browser, because it sends the client secret.

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -u 1:YOUR_CLIENT_SECRET \
  -d grant_type=authorization_code \
  -d code=AUTH_CODE \
  -d redirect_uri=https://app.example/callback \
  -d code_verifier=YOUR_VERIFIER
```

The `-u` flag sends the client id and secret as HTTP Basic auth. You can also send them as form fields instead.

You get back the token pair:

```json
{
  "access_token": "opaque-random-string",
  "token_type": "Bearer",
  "expires_in": 3600,
  "refresh_token": "opaque-random-string",
  "scope": "openid profile read",
  "id_token": "eyJ..."
}
```

The `id_token` is there because you asked for the `openid` scope. Check its signature against the JWKS at `/.well-known/jwks.json`, and check `iss`, `aud`, `exp`, and the `nonce` against the one you saved. Then `sub` is the user id. For more profile data, call UserInfo with the access token.

Keep both tokens in the user's session. If the swap fails with `invalid_grant`, check that the `redirect_uri` matches the registered one exactly, and that the `code_verifier` is the one that made the `code_challenge`. A failed exchange does not burn the code, so a correct retry still works. Replaying a code that was already used revokes the tokens it issued.

### Refresh tokens

An access token lasts 60 minutes. A refresh token lasts 14 days and gets you a new pair without making the user sign in again.

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -u 1:YOUR_CLIENT_SECRET \
  -d grant_type=refresh_token \
  -d refresh_token=<redacted>
```

You get back a new pair, and the old refresh token stops working. If a refresh token is presented twice, the server treats it as theft and revokes the whole family, after a short grace window for a client that retried and missed the new pair.

### Revoke tokens

To revoke a token, send it to the revoke endpoint. It always answers 200, even for a token it does not know, so a caller cannot probe for valid tokens.

```console
$ curl -X POST https://auth.example.com/oauth/revoke \
  -u 1:YOUR_CLIENT_SECRET \
  -d token=<redacted>
```

Revoking a refresh token also revokes the access token it was issued with. To revoke everything for a user, for example when they change their password, call `revoke_all_for_user` from code.

## Personal Access Tokens

A personal access token is a long-lived token for one user, issued directly, with no authorize screen. Use it for scripts, CLIs, and tests. Do not use it for a browser app acting for a user. That is what the code flow is for.

### Issuing tokens

Create a client for Server 2 first. You can do it from the command line:

```console
$ laravel passport:client --name "My App" --redirect https://app.example/callback
Client ID: 1
Client secret: hidden (pass --show-secret to display it at creation)
```

The secret is shown once. It is never stored in plaintext.

Then issue a token for a user from code:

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

The arguments are the user id, the client id, a name for the token, and the scopes. The token is shown once. Store it where the script can read it, and never commit it.

You can also issue one from the command line:

```console
$ laravel passport:token --user 42 --client 1 --name api --show-token
```

### Using tokens

Send the token as a Bearer token:

```console
$ curl https://auth.example.com/api/notes \
  -H "Authorization: Bearer <redacted>"
```

### Revoking tokens

Revoke a personal access token the same way as any other token, through the revoke endpoint. A user can also see and revoke their own tokens at `GET /oauth/tokens` and `POST /oauth/tokens/{id}/revoke`, which use the session, not a client secret.

## Client Credentials

The client credentials grant is for machine-to-machine calls, where no user is involved. A worker service authenticates as itself and gets a token with no user attached.

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -u 1:YOUR_CLIENT_SECRET \
  -d grant_type=client_credentials \
  -d scope=read
```

```json
{
  "access_token": "opaque-random-string",
  "token_type": "Bearer",
  "expires_in": 3600,
  "scope": "read"
}
```

The token has no user. When you read it in a handler, `user_id` is `None`. Never read it as user 0. A client-credentials client does not need redirect URIs, so you may create one with an empty redirect list.

## Device Flow

The device flow is for a device with no browser and no keyboard, like a TV or a CLI on a remote machine. The device asks for a code, the user approves it on another device, and the device polls for its tokens.

First the device asks for a code:

```console
$ curl -X POST https://auth.example.com/oauth/device/code \
  -d client_id=1 \
  -d scope=read
```

```json
{
  "device_code": "DEVICE_CODE",
  "user_code": "WDJB-MJHT",
  "verification_uri": "https://auth.example.com/oauth/device",
  "verification_uri_complete": "https://auth.example.com/oauth/device?user_code=WDJB-MJHT",
  "expires_in": 600,
  "interval": 5
}
```

Show the user the `user_code` and the `verification_uri`. They open the URI on their phone, sign in, and enter the code. Meanwhile the device polls the token endpoint every `interval` seconds:

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -d grant_type=urn:ietf:params:oauth:grant-type:device_code \
  -d device_code=DEVICE_CODE \
  -d client_id=1
```

While the user has not approved yet, the server answers `authorization_pending`. Poll too fast and it answers `slow_down`. Once approved, the poll returns the token pair.

## Pushed Authorization Requests

A pushed authorization request (PAR) lets the client send the authorize parameters to the server first, over an authenticated call, and then redirect the user with a short reference instead of a long URL full of parameters. Use it when the authorize URL would carry a lot of data, like rich authorization details, or when you do not want the parameters visible in the browser history.

```console
$ curl -X POST https://auth.example.com/oauth/par \
  -u 1:YOUR_CLIENT_SECRET \
  -d response_type=code \
  -d client_id=1 \
  -d redirect_uri=https://app.example/callback \
  -d scope=openid%20read \
  -d state=STATE_YOU_GENERATED \
  -d code_challenge=CHALLENGE_FROM_ABOVE \
  -d code_challenge_method=S256
```

```json
{
  "request_uri": "urn:ietf:params:oauth:request_uri:abc123",
  "expires_in": 60
}
```

The `request_uri` works once and lives 60 seconds. Redirect the user to:

```
https://auth.example.com/oauth/authorize?request_uri=urn:ietf:params:oauth:request_uri:abc123&client_id=1
```

From there the flow is the same as the plain code flow.

## Protecting Routes

Attach the middleware to a route, and the request must carry a valid Bearer token. Read the token in the handler from the request extensions.

```rust
use laravel::http::Request;
use rupirate_passport::{authenticate_with_passport, require_passport_scope, AccessToken};

route
    .get("/api/notes", notes)
    .middleware(authenticate_with_passport)
    .middleware(require_passport_scope("notes.read".to_string()));

pub async fn notes(request: Request) -> laravel::Result<String> {
    let Some(token) = request.extension::<AccessToken>() else {
        laravel::abort!(401);
    };
    // A client-credentials token has no user. Never read it as user 0.
    // Match on `user_id`: `Some(id)` is a user token, `None` is a client token.
    match token.user_id {
        Some(id) => Ok(format!("user {id}")),
        None => Ok(format!("client {}", token.client_id)),
    }
}
```

`authenticate_with_passport` checks the token and puts the `AccessToken` in the request extensions. `require_passport_scope` checks the token carries the scope, and answers 403 when it does not. Attach the scope middleware after the authentication middleware.

### Scopes

A scope is a string like `notes.read`. A token carries the scopes it was granted, and `token_can` checks one:

```rust
if token.token_can("notes.read") {
    // ...
}
```

Wildcards work: a scope of `notes.*` covers `notes.read` and `notes.write`, but not `notes` itself and not `billing.read`. A token with no scopes carries none. The `openid` scope is never restricted by a per-client allow list.

### DPoP

A DPoP-bound token is tied to a key the client holds, so a stolen token cannot be used from another machine. A DPoP-bound token presented as a plain Bearer token is rejected with a 401. To accept one, attach `require_passport_dpop` instead of `authenticate_with_passport` on that route. The middleware checks the proof, the `ath` binding, and the key, and answers 401 with a `WWW-Authenticate: DPoP` header when the proof is missing or wrong. UserInfo enforces the same rule: a DPoP-bound token needs a valid proof there too.

## Managing Clients and Tokens

Most client work happens through the `Passport` service, resolved from the container. The common methods:

- `create_client` and `create_public_client`, plus the `_with_options` variants for per-client lifetimes, allowed scopes, and skipping consent. `create_client` returns the client and the secret, and the secret is shown once.
- `list_clients`, `find_client`, `update_client`, `rotate_client_secret`, `revoke_client`.
- `revoke_family` and `revoke_all_for_user`, for wiping a token family or everything a user holds.
- `list_audit_events`, for reading the audit trail from code.

For example, to create a client from code:

```rust
let (client, secret) = passport
    .create_client("My App", None, &["https://app.example/callback".to_string()], false)
    .await?;
```

The arguments are the name, the owning user id (`None` for a client with no owner), the redirect URIs, and whether it is a personal access client. The secret is returned once, in the `String`.

### The commands

```console
$ laravel passport:client --name "My App" --redirect https://app.example/callback
$ laravel passport:token --user 42 --client 1 --name api --show-token
$ laravel passport:purge
$ laravel passport:audit
```

`passport:client` prints the secret only with `--show-secret`. `passport:token` prints the token only with `--show-token`. `passport:purge` deletes expired auth codes and expired or revoked tokens. Run it on a schedule; daily is enough. `passport:audit` prints the 20 most recent audit events.

### Introspection

A resource server can ask the authorization server whether a token is active:

```console
$ curl -X POST https://auth.example.com/oauth/introspect \
  -u 1:YOUR_CLIENT_SECRET \
  -d token=<redacted>
```

A token only answers to the client it was issued to. Another client asking about it gets `active: false`. To let a resource server introspect any client's token, mark that client as a resource server with `set_client_resource_server`, and check `aud` and `scope` in the response yourself. The server does not check the audience for you.

### Discovery

Any client can learn the server's endpoints and keys without configuration:

```console
$ curl https://auth.example.com/.well-known/openid-configuration
$ curl https://auth.example.com/.well-known/jwks.json
$ curl https://auth.example.com/.well-known/oauth-authorization-server
```

## Testing

Use `acting_as` to test a protected route. It mints a real token for a user and returns the token string:

```rust
let token = passport
    .acting_as(42, &["read".into()])
    .await?;

// Send the request with:
// Authorization: Bearer {token}
```

The token is a real row in `oauth_access_tokens`, so your route sees a real token. The helper creates a personal access client called `acting_as` the first time it runs and reuses it after that. It is test-only. Never call it from application code. A production route that mints tokens without authorization is an open door.

You can also test with a real flow. Create a client and a user, then call the service directly. The crate's own test suite does this throughout, and it is the best example of how the service methods fit together.

## Security

Three things to get right before you ship:

- Serve the authorize and token endpoints over TLS, always. Redirect URIs must be `https`, except `http` on `localhost` for local development. Native apps may use a reverse-domain scheme like `com.example.app:/callback`. Bare schemes are rejected.
- Keep the token routes rate-limited. The default is 60 requests per minute per client IP. The authorize and device routes run behind the framework's `Authenticate` middleware, so a guest never reaches the consent screen.
- Run `passport:purge` on a schedule. A revoked refresh token is kept until it expires, because it is the tripwire that detects reuse, so purge never deletes one early.

Three facts that shape the design. Refresh-token reuse revokes the whole family, after a short grace window for a client that retried and missed the new pair. Replaying an authorization code revokes the tokens it issued. A failed code exchange does not burn the code, so a correct retry still works.

Log out properly. The logout endpoint ends the session at the authorization server and revokes all of that user's tokens for the client, in every session, not just the one logging out. If you only revoke the tokens and leave the session, the next authorize request skips login entirely.

Set the production settings from the Configuration section before you ship: a real issuer, a real signing key, an encryption key for client secrets, and a registration token so registration is not open.

The full security notes, with the rest of the defences, are in [DOCUMENTATION.md](DOCUMENTATION.md#security). The full reference, with every route, error, and config key, is in [DOCUMENTATION.md](DOCUMENTATION.md).
