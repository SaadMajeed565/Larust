# Passport

## What is OAuth2?

### Which flow do I need?

| Your situation | Read this |
|---|---|
| Web app, users sign in | [Web app with login](#web-app-with-login) |
| Mobile app or single-page app | [Mobile app or SPA](#mobile-app-or-spa) |
| Background worker, no user | [Service-to-service](#service-to-service) |
| CLI, smart TV, or IoT device | [Device flow](#device-flow) |
| High-security third-party app | [PAR + DPoP](#par-dpop) |
| One service acting for a user, calling another | [Token exchange](#token-exchange) |
| API keys for users | [Tokens for scripts](#tokens-for-scripts) |
| Passwordless push approval | [CIBA](#ciba) |

OAuth2 is a way for one app to act on a user's behalf without ever seeing the
user's password. Say you build a notes app, call it Server 1, and another
app, Server 2, wants to read a user's notes. The user doesn't hand their
password to Server 2. Instead, Server 2 sends the user to Server 1. The user
signs in there and says "yes, Server 2 may read my notes." Server 1 gives
Server 2 a token. Server 2 shows that token every time it asks Server 1 for
notes. The token only works for what the user agreed to, and it stops working
when it runs out or gets taken back.

Server 1 is the one that installs Passport. Server 2 doesn't install
anything. It just talks to Server 1.

Four parts play a role in this:

- **The user** owns the data. They sign in on Server 1 and say yes or no.
- **The client** is Server 2, the app asking for access. It has an id, and
  sometimes a secret.
- **The authorization server** is Passport, installed on Server 1. It checks
  the user, hands out tokens, and checks them again on every request.
- **The resource server** is Server 1's API. It trusts the tokens Passport
  issued.

The dance goes like this. Server 2 sends the user to Server 1. The user signs
in and agrees. Server 1 sends the user back to Server 2 with a short code.
Server 2 swaps that code for an access token at Server 1. Server 2 shows the
access token to Server 1's API. Server 1's API asks Passport, or checks the
token itself, whether it's still good. That's the whole thing. Everything in
this guide is one version of that dance.

Passport is the authorization server in that story. It runs inside Server 1's
Laravel Rust app, hands out the tokens, and checks them. It never sees a
user's password. Users sign in through Server 1's own login page, and
Passport only ever sees the session that login made. There is no password
grant, by design.

> **Not on crates.io yet.** Install from a path dependency, see
> [Upgrade](#upgrade).

## Installation

### Add the dependency

Add the crate to your app's `Cargo.toml`:

```toml
[dependencies]
rupirate-passport = { path = "../rupirate/rupirate-passport" }
```

The path is relative to your app's `Cargo.toml`. Run `cargo build` and the
crate is in your app.

### Register the provider

Next, register the provider. This wires up three things: the config section
your app reads, the `Passport` service your code calls, and the `/oauth` routes
the flows use:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_passport::PassportServiceProvider);
})
```

From here on, your app has a `Passport` service you can resolve, and the
`/oauth` routes answer requests.

### Run the migrations

Now run the migrations:

```console
$ laravel migrate
```

This creates 13 tables in your app's database. The migration files live in the
crate, under `database/migrations/`, 18 files, registered by the provider, so
`laravel migrate` picks them up on its own. You don't copy them anywhere.

Here is what lands in your database:

| Table | What it holds |
|---|---|
| `oauth_clients` | Your clients: id, name, secret hash, redirect URIs, per-client settings |
| `oauth_access_tokens` | Access tokens: id (the SHA-256 of the token), user, client, scopes, expiry |
| `oauth_refresh_tokens` | Refresh tokens: family id, which token replaced it, when it was revoked |
| `oauth_auth_codes` | Authorization codes waiting to be swapped for tokens |
| `oauth_device_codes` | Device codes waiting for a user to approve them |
| `oauth_par_requests` | Pushed authorization requests, waiting to be used once |
| `oauth_dpop_jtis` | DPoP proof ids, so a proof can't be replayed |
| `oauth_dpop_nonces` | DPoP nonces the server handed out |
| `oauth_client_assertion_jtis` | Client JWT assertion ids, so an assertion can't be replayed |
| `oauth_consents` | Remembered consents: which user agreed to which client and scopes |
| `oauth_registration_tokens` | Tokens for dynamic client registration |
| `oauth_ciba_requests` | CIBA requests waiting for the user to decide |
| `oauth_audit_log` | Every important event: token issued, token revoked, family revoked |

Only the SHA-256 of a token is stored, never the token itself. A stolen
database dump doesn't hand out live tokens.

### Create your first client

Now make a client. This is the app that will ask for tokens:

```console
$ laravel passport:client --name "My App" --redirect https://app.example/callback
Client ID: 1
Client secret: hidden (pass --show-secret to display it at creation)
```

You'll see a client id and a note that the secret is hidden. A row appears in
`oauth_clients` with the name and redirect URI you gave. The secret is hashed
before it's stored, the plain secret never touches the database.

To see the secret, pass `--show-secret`. It prints once. If you lose it, you
rotate it (see [Managing clients](#managing-clients)), you can't get it back.

### Set a signing key

Passport signs ID tokens and JWTs with RS256. If you don't set a key, it makes
an ephemeral RSA-2048 keypair the first time it needs one, and that key
changes every time the server restarts, which kills every outstanding ID token.
So set one for anything beyond local development. Make one with `openssl
genpkey`, which writes PKCS#8 (PKCS#1 also works — `openssl genrsa` writes
that):

```console
$ openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out private-key.pem
```

Then set the env var to the file's contents, with real newlines. A literal
`\n` in the value does not work, Passport reads the string as-is:

```console
$ export PASSPORT_JWT_PRIVATE_KEY_PEM="$(cat private-key.pem)"
```

If you keep it in a `.env` file, put real newlines inside the quotes, not
`\n` escapes.

With a key set, your tokens survive restarts, and other servers can check them
against the public key at `/.well-known/jwks.json`.

### Set the issuer

Set the issuer to your app's base URL. ID tokens carry it, and other servers
check it:

```console
PASSPORT_ISSUER=https://auth.example.com
```

The default is `http://localhost:8000`. That works on your machine, but a
token stamped with `http://localhost:8000` gets turned away anywhere else.

## Quickstart

This gets you a signed-in user and an access token in about five minutes. It
assumes Passport is installed and the migrations have run.

We use the same example values through this whole guide: the authorization
server is `https://auth.example.com`, your app is `https://app.example`, and
the client is `1`. Swap in your real domains.

### Create a client

```console
$ laravel passport:client --name "Web App" --redirect https://app.example/callback --show-secret
Client ID: 1
Client secret: YOUR_CLIENT_SECRET
```

The secret prints once. Only its hash lands in `oauth_clients`. Keep it on
your server. It must never reach the browser.

### Make a PKCE pair

Your app makes a random `code_verifier` for each login and sends only its hash,
the `code_challenge`, with the authorize request. The server checks they
match when the code is swapped, so a stolen code is useless without the
verifier.

```rust
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::RngCore;
use sha2::{Digest, Sha256};

fn generate_pkce() -> (String, String) {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}
```

Keep the verifier in the user's session. You'll need it again when the code
comes back.

### Send the user to authorize

When the user clicks sign in, make a fresh `state`, `nonce`, and PKCE pair,
save all three in the session, and send the user to the authorize URL:

```rust
use laravel::http::{IntoResponse, Redirect, Request, Response};

// STUB: replace with your app's session store.
fn session_set(_request: &Request, _key: &str, _value: &str) {}

fn random_string() -> String {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub async fn login(request: Request) -> laravel::Result<Response> {
    let (verifier, challenge) = generate_pkce();
    let state = random_string();
    let nonce = random_string();

    session_set(&request, "oauth_state", &state);
    session_set(&request, "oauth_nonce", &nonce);
    session_set(&request, "oauth_code_verifier", &verifier);

    let url = format!(
        "https://auth.example.com/oauth/authorize\
         ?response_type=code\
         &client_id=1\
         &redirect_uri=https://app.example/callback\
         &scope=openid%20profile%20read\
         &state={state}\
         &nonce={nonce}\
         &code_challenge={challenge}\
         &code_challenge_method=S256"
    );
    Ok(Redirect::to(&url).into_response())
}
```

The user lands on your login page, signs in, and sees the consent screen.
`state` stops CSRF, your app checks it matches on the way back. `nonce` goes
into the ID token so your app can check it wasn't replayed. The `openid`
scope is what gets you an ID token.

When the user agrees, the server sends them back to your callback URL:

```
https://app.example/callback?code=AUTH_CODE&state=STATE_YOU_GENERATED
```

`AUTH_CODE` is the authorization code. It lives 10 minutes and works once. A
row for it sits in `oauth_auth_codes` until it's swapped or runs out.

### Handle the callback

Your callback handler checks the `state`, then swaps the code for tokens. The
swap runs on your server, never in the browser, because it sends the client
secret. The code's row is marked revoked in `oauth_auth_codes` as it's swapped, and
two rows appear, one in `oauth_access_tokens`, one in
`oauth_refresh_tokens`:

```rust
use laravel::http::{IntoResponse, Query, Redirect, Request, Response};
use serde::Deserialize;

#[derive(Deserialize)]
struct CallbackQuery {
    code: String,
    state: String,
}

// STUB: replace with your app's session store.
fn session_get(_request: &Request, _key: &str) -> String {
    String::new()
}

// STUB: replace with your app's session store.
fn session_set(_request: &Request, _key: &str, _value: &str) {}

pub async fn callback(
    Query(query): Query<CallbackQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let expected_state = session_get(&request, "oauth_state");
    let code_verifier = session_get(&request, "oauth_code_verifier");

    if query.state != expected_state {
        laravel::abort!(400, "state mismatch");
    }

    let response = reqwest::Client::new()
        .post("https://auth.example.com/oauth/token")
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", query.code.as_str()),
            ("redirect_uri", "https://app.example/callback"),
            ("client_id", "1"),
            ("client_secret", "YOUR_CLIENT_SECRET"),
            ("code_verifier", code_verifier.as_str()),
        ])
        .send()
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    let pair: serde_json::Value = response
        .json()
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    // STUB: store the tokens in the user's session.
    if let Some(access) = pair["access_token"].as_str() {
        session_set(&request, "access_token", access);
    }
    if let Some(refresh) = pair["refresh_token"].as_str() {
        session_set(&request, "refresh_token", refresh);
    }
    Ok(Redirect::to("/dashboard").into_response())
}
```

You need `reqwest` and `serde` in your app's `Cargo.toml` for this handler.

### Use the token

The swap gives you a token pair:

```json
{
  "access_token": "opaque-random-string",
  "token_type": "Bearer",
  "expires_in": 3600,
  "refresh_token": "opaque-random-string",
  "scope": "openid profile read",
  "id_token": "eyJhbGciOiJSUzI1NiIsImtpZCI6IjEyMzQifQ.eyJpc3MiOi..."
}
```

Call your API with it:

```console
$ curl https://app.example/api/notes \
  -H "Authorization: Bearer opaque-random-string"
```

Your API checks the token against `oauth_access_tokens`. The access token
lasts 60 minutes. When it runs out, the refresh token gets you a new pair,
see [Refresh tokens](#refresh-tokens).

### See who signed in

Decode the `id_token` and check its signature against
`https://auth.example.com/.well-known/jwks.json`, its `iss` is
`https://auth.example.com`, its `aud` is your client id (`"1"`), its `exp` is
in the future, and its `nonce` matches the one you saved in the session. Then
`sub` is the user id. A decoded ID token looks like this:

```json
{
  "iss": "https://auth.example.com",
  "sub": "42",
  "aud": "1",
  "exp": 1764800000,
  "iat": 1764796400,
  "auth_time": 1764796300,
  "nonce": "NONCE_YOU_GENERATED"
}
```

For more profile data, call UserInfo:

```console
$ curl https://auth.example.com/oauth/userinfo \
  -H "Authorization: Bearer opaque-random-string"
```

```json
{ "sub": "42", "name": "Ada Lovelace", "email": "ada@example.com" }
```

The `name` and `email` come from your app's UserInfo hook. See
[Hooks](#hooks). Without a hook, UserInfo returns only `sub`. Two rules
shape what comes back. The token needs the `openid` scope — without it,
UserInfo answers 403. And a claim is released only for a scope the token
carries: `name` needs `profile`, `email` needs `email`, and so on. A claim
for a scope the token was never granted is dropped, and a claim with no
standard mapping (a custom claim from the hook) is dropped too. A
DPoP-bound token needs a valid DPoP proof at UserInfo, just as it does on
a protected route; presented as a plain bearer token it is refused.

## Concepts

### Clients

A client is an app that asks Passport for tokens. It has an id, a name,
redirect URIs, and, for confidential clients, a secret. A client may belong
to a user or be a first-party app with no owner. Each client is a row in
`oauth_clients`.

There are two kinds. A **confidential** client is a server-side app that can
keep a secret. It proves itself with the secret (or a JWT) at the token
endpoint. A **public** client is a mobile app or SPA that can't keep a secret.
It has no secret and must use PKCE.

You can make one with the command, or from code:

```rust
use rupirate_passport::{Passport, PassportConfig};

let passport = Passport::new(PassportConfig::default());
let (client, secret) = passport
    .create_client("Web App", None, &["https://app.example/callback".into()], false)
    .await?;
// `secret` is the plaintext, shown once. Only its hash is stored.
```

A client needs no redirect URIs at creation. An empty list is fine. The
authorize flow fails later if there's no matching URI, so a
client-credentials-only client can be made with none.

Redirect URIs follow RFC 8252. A confidential client accepts only `https`
URIs, or `http` on a loopback address (`localhost`, `127.0.0.1`, `[::1]`).
A public client may also use a reverse-domain private-use scheme, like
`com.example.app:/callback` — the scheme must contain a dot, so a bare
scheme like `myapp://callback` is rejected. Dangerous schemes
(`javascript:`, `data:`, `file:`, `vbscript:`), fragments, and whitespace
are rejected for every client, as is plain `http` on a non-loopback host.
At authorize time, a loopback redirect URI matches regardless of port
(`http://127.0.0.1:8080/callback` matches a registered
`http://127.0.0.1/callback`), but the host must match exactly:
`localhost`, `127.0.0.1`, and `[::1]` are three different hosts.

### Tokens

- **Access token**: a random string by default, or an RS256 JWT if you set
  `access_token_format = "jwt"`. Lasts 60 minutes. Its row lives in
  `oauth_access_tokens`, keyed by the SHA-256 of the token.
- **Refresh token**: gets you a new access token without another sign-in.
  Lasts 14 days and rotates on every use: the old one stops working, and using
  it twice revokes the whole family. Its row lives in `oauth_refresh_tokens`.
- **ID token**: an RS256 JWT that says who signed in (`sub`, `iss`, `aud`,
  `exp`, `auth_time`, `nonce`). Only issued when you ask for the `openid`
  scope. It's signed, not stored.
- **Authorization code**: short-lived (10 minutes), single-use. Its row lives
  in `oauth_auth_codes` until it's swapped or runs out.

### Scopes

Scopes are the permissions a client asks for, like `read` or `write`. You
define the list in config (`PASSPORT_SCOPES`, comma-separated). A token carries
only the scopes the user agreed to, and your API checks them with
`require_passport_scope("read")`.

The `openid` scope is special: it asks for an ID token. `openid` is never
blocked by a client's `allowed_scopes`.

### PKCE

PKCE stops authorization-code interception. The client makes a random
`code_verifier`, sends only its hash (the `code_challenge`) with the authorize
request, and sends the verifier with the token request. The server checks they
match. It's required for public clients and a good idea for confidential ones.

The server's PKCE mode is `PASSPORT_PKCE_MODE`: `public` (the default, public
clients only), `all`, or `off`. A client can override it with its own
`pkce_required` flag on its row in `oauth_clients`: `true` forces PKCE on,
`false` turns it off even under mode `all`, and no value follows the mode.
There is no service method to set it yet, so set the column directly.

## What it does not do

Passport is an authorization server, not a login system. A few things it
deliberately does not do:

- **No password grant.** There is no way to swap a username and password for a
  token. Users sign in through your own login page, and Passport only ever
  sees the session that login made.
- **No implicit grant.** Tokens are never handed out in a redirect URL. Use
  the authorization code flow with PKCE instead.
- **No mTLS (RFC 8705).** The framework exposes only the socket address to
  handlers, so there is no TLS peer certificate to check.
- **No SAML2 bearer (RFC 7522).** No XML canonicalization crate exists in the
  registry, so SAML assertions cannot be checked safely.
- **No conformance claim.** Passport has not yet been validated against the
  OpenID conformance suite.
- **No account check of its own.** Passport does not check whether a user is
  suspended or deleted. Register a `user_validator` hook and it checks at
  authorize, refresh, token exchange, device and CIBA approval, and
  introspection. See [Hooks](#hooks).

## Web app with login

This is the flow for your own web app: a user signs in with their account on
your server, and your app gets an access token to call your API and an ID token
to know who signed in. It's the same flow as the [Quickstart](#quickstart),
written out in full, step by step, with what you'll see at each step.

If your app can't keep a secret, a mobile app or a single-page app, use
[Mobile app or SPA](#mobile-app-or-spa) instead. If there's no user at all,
use [Service-to-service](#service-to-service).

### Create a client

Make a client for your app:

```console
$ laravel passport:client --name "Web App" --redirect https://app.example/callback --show-secret
Client ID: 1
Client secret: YOUR_CLIENT_SECRET
```

You'll see the client id and the secret. A row appears in `oauth_clients`
with the name and redirect URI. Only the secret's hash is stored.

The client secret must never reach the browser. Only your server sends it,
when it swaps the code. If it leaks, rotate it right away, see
[Managing clients](#managing-clients).

### Make a PKCE pair

Make a random `code_verifier` per login and keep it in the user's session.
Send only its hash, the `code_challenge`, with the authorize request. The
code is in the [Quickstart](#make-a-pkce-pair).

PKCE is optional for confidential clients, but use it anyway. It costs nothing
and stops code interception: a stolen code is useless without the verifier.
For public clients it's required.

### Redirect to authorize

Send the user to this URL:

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

The user lands on your login page. After they sign in, they see the consent
screen. `state` stops CSRF, your app checks it matches on the way back.
`nonce` goes into the ID token so your app can check it wasn't replayed. The
`openid` scope is what gets you an ID token. The redirect back carries an
`iss` parameter with the issuer, on success and on error (RFC 9207). Your app
can check it matches your issuer.

You don't define this route. Registering the provider adds it for you.

You can also pass:

- `prompt=login`: make the user sign in again, even with a session.
- `prompt=consent`: show the consent screen, even if they already agreed.
- `prompt=none`: never show a page. If the user isn't signed in and agreed,
  the server sends them back with `error=login_required` instead.
- `max_age=300`: the user's sign-in must be less than 300 seconds old, or the
  server returns `login_required`.
- `acr_values=urn:mace:incommon:iap:gold`: the authentication context you
  want. See [Step-up auth and consent](#step-up-auth-and-consent).

### The consent screen

After signing in, the user sees the authorize page:

> **Authorize Web App**
>
> Web App is asking for access to your account.
>
> It will be able to:
> - [x] **Read your profile**
> - [x] **Read your data**
>
> [Authorize] [Deny]

Each requested scope shows as a checkbox, checked by default, with its
description next to it when one is configured. The user can uncheck scopes,
and the code carries only the ones they approved. A row appears in
`oauth_consents` recording what they agreed to, so the next time the same
client asks for the same scopes, the screen is skipped. `prompt=consent`
forces it to show again.

If the user says no, the server sends them back with
`?error=access_denied&state=...`. Show them a message. Don't retry quietly.

The page is a view Passport renders (`passport::authorize`). There is no hook
or setting to customize it. The only way to show your own screen is to turn
Passport's routes off (`PASSPORT_ROUTES=false`) and write your own authorize
handlers.

For an app you control and trust, you can skip the consent screen entirely.
Set the client's `skip_consent` flag, with `ClientOptions.skip_consent` at
creation or `set_client_skip_consent` later, and the authorize flow goes
straight to the code without showing the screen. Only do this for your own
first-party apps. A third-party client with this flag is a security hole.

### Handle the callback

When the user agrees, the server sends them to:

```
https://app.example/callback?code=AUTH_CODE&state=STATE_YOU_GENERATED
```

`AUTH_CODE` is the authorization code. It lives 10 minutes and works once. A
row for it sits in `oauth_auth_codes` until it's swapped or runs out.

Your callback handler checks the `state`, then swaps the code for tokens. The
full handler is in the [Quickstart](#handle-the-callback). The swap itself,
from your server:

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -u 1:YOUR_CLIENT_SECRET \
  -d grant_type=authorization_code \
  -d code=AUTH_CODE \
  -d redirect_uri=https://app.example/callback \
  -d code_verifier=YOUR_VERIFIER
```

`YOUR_VERIFIER` is the `code_verifier` from the PKCE step. The `-u` flag sends
the client id and secret as HTTP Basic auth; you can also send them as form
fields instead.

What happens on the server: the code's row is marked revoked in
`oauth_auth_codes`, and two rows appear, one in `oauth_access_tokens`, one in
`oauth_refresh_tokens`. An event lands in `oauth_audit_log` saying a token was
issued. You get back the token pair.

Keep both tokens in the user's session. The access token lasts 60 minutes; the
refresh token lasts 14 days and gets you a new pair without another sign-in.
See [Refresh tokens](#refresh-tokens).

If the swap fails with `invalid_grant`, check the `redirect_uri` matches the
registered one exactly, and the `code_verifier` is the one that made the
`code_challenge`. See [Troubleshooting](#troubleshooting).

### Check the ID token

The full ID token check, with an example of a decoded token, is in the
[Quickstart](#see-who-signed-in). Check the signature against the JWKS, the
`iss`, the `aud`, the `exp`, and the `nonce` against the one you saved in the
session. Then `sub` is the user id, and `auth_time` is when the user signed
in. For more profile data, call UserInfo with the access token (see the
[Quickstart](#see-who-signed-in)).

The `name` and `email` come from your app's UserInfo hook. See
[Hooks](#hooks). Without a hook, UserInfo returns only `sub`.

### Call your API

```console
$ curl https://app.example/api/notes \
  -H "Authorization: Bearer opaque-random-string"
```

Your API looks the token up in `oauth_access_tokens`. How it checks the token
is in [Protecting your API](#protecting-your-api).

### Log out

When the user signs out of your app, send them to the logout URL so the
authorization server knows too:

```
https://auth.example.com/oauth/logout
  ?id_token_hint=ID_TOKEN_FROM_ABOVE
  &post_logout_redirect_uri=https://app.example/logged-out
  &state=STATE
```

The server checks the `id_token_hint`, revokes all of the user's tokens for
that client, and ends the OP session. Their rows in `oauth_access_tokens` and
`oauth_refresh_tokens` get marked revoked, and it redirects to
`post_logout_redirect_uri`, but only if that URI is registered for the client.
See [Logout](#logout) for front-channel and back-channel logout.

## Mobile app or SPA

Use this when the app can't keep a secret: a mobile app, a single-page app, or
any client running on a device the user controls. It's the same authorization
code flow as the web app, but with a **public client**, no secret, and PKCE
is required.

### Create a public client

There is no `--public` flag on `passport:client`. A public client is made
through dynamic registration, with `token_endpoint_auth_method` set to `none`:

```console
$ curl -X POST https://auth.example.com/oauth/register \
  -d client_name=Mobile App \
  -d redirect_uris=com.example.app:/callback \
  -d token_endpoint_auth_method=none
```

```json
{
  "client_id": "3",
  "client_secret": null,
  "client_id_issued_at": 1764796400,
  "client_secret_expires_at": 0,
  "registration_access_token": "REGISTRATION_TOKEN",
  "registration_client_uri": "https://auth.example.com/oauth/register/3"
}
```

No secret is made, and no secret hash is stored. The redirect URI is your
app's reverse-domain scheme (`com.example.app:/callback`), or an `https` App
Link / Universal Link. The client lands in `oauth_clients` with no secret.
You can also make one from code with `create_public_client`, see
[Managing clients](#managing-clients).

### The flow

It's the same as the web app, with two differences:

1. There's no client secret. The token swap sends only `client_id`, `code`,
   `redirect_uri`, and `code_verifier`.
2. PKCE is required. The server turns away a public client that leaves out the
   `code_challenge`.

Make the PKCE pair (the code is in the [Quickstart](#make-a-pkce-pair)), then
redirect the user to:

```
https://auth.example.com/oauth/authorize
  ?response_type=code
  &client_id=3
  &redirect_uri=com.example.app:/callback
  &scope=openid%20profile%20read
  &state=STATE_YOU_GENERATED
  &nonce=NONCE_YOU_GENERATED
  &code_challenge=CHALLENGE_FROM_ABOVE
  &code_challenge_method=S256
```

The user signs in and agrees in the browser, and your app gets the code at
`com.example.app:/callback?code=AUTH_CODE&state=...`. Swap it:

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -d grant_type=authorization_code \
  -d code=AUTH_CODE \
  -d redirect_uri=com.example.app:/callback \
  -d client_id=3 \
  -d code_verifier=YOUR_VERIFIER
```

Never ship a client secret inside a mobile app or SPA. Anything in the app can
be pulled out. If your app needs stronger binding, use DPoP (see
[PAR + DPoP](#par-dpop)).

## Device flow

Use this for a CLI, a smart TV, or an IoT device, anything with no browser or
no keyboard. The device shows a code, and the user signs in on their phone or
computer to approve it.

### Ask for a device code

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

A row appears in `oauth_device_codes` with the device code (hashed) and the
user code. Show the user the `user_code` and the verification URI (or a QR code
for the complete URI). The code lives 10 minutes.

### Poll for the token

While the user approves, poll the token endpoint every `interval` seconds:

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -d grant_type=urn:ietf:params:oauth:grant-type:device_code \
  -d device_code=DEVICE_CODE \
  -d client_id=1
```

Until the user approves, you get `authorization_pending`. If you poll too fast,
you get `slow_down`, wait longer before the next poll. When the user approves,
the device code's row is deleted from `oauth_device_codes`, token rows appear
in `oauth_access_tokens` and `oauth_refresh_tokens`, and you get a token pair,
just like the authorization code flow. If they say no, you get
`access_denied`. If the code runs out, `expired_token`.

### Approve

The user opens the verification URI, signs in, and types in the `user_code`.
They see the same consent screen as the web flow, then the device gets its
tokens.

## Service-to-service

This is the client credentials grant. Use it when a background worker or
another service calls your API and there's no user involved. The client proves
itself with its own secret and gets a token for itself.

### Create a client

A client for this flow needs no redirect URIs:

```console
$ laravel passport:client --name "Worker" --show-secret
Client ID: 2
Client secret: WORKER_SECRET
```

A row appears in `oauth_clients` with no redirect URIs. Or make it from code
with an empty redirect list:

```rust
let (client, secret) = passport
    .create_client("Worker", None, &[], false)
    .await?;
```

### Get a token

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -u 2:WORKER_SECRET \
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

A row appears in `oauth_access_tokens` with `user_id` set to nothing. There's
no refresh token and no ID token, there's no user. When the token runs out,
ask for a new one the same way.

The token's `user_id` is `None`. Your API has to deal with a token that has no
user, check `token.user_id` and treat `None` as "this is a service, not a
person", not as user `0`. See [Protecting your API](#protecting-your-api).

You can limit which scopes a client may ask for with its `allowed_scopes`
(see [Managing clients](#managing-clients)). A request for a scope outside
that list gets turned away.

## Tokens for scripts

Sometimes a user needs a token for themselves without the whole redirect dance,
for a script, a CLI, or a tool they run. A personal access token is a
long-lived token (1 year) tied to a user, with no refresh token.

### Create one

```rust
let token = passport
    .personal_access_token(42, 1, "My script", &["read".into()])
    .await
    .map_err(|e| laravel::Error::msg(e.to_string()))?;
```

Or from the command line:

```console
$ laravel passport:token --user 42 --client 1 --name "My script" --scope read --show-token
Token: PERSONAL_TOKEN
```

Pass `--show-token` to print the token. Without it, the token prints as hidden
and you can't get it back. The token prints once, and a row appears in
`oauth_access_tokens` with `user_id` set to `42` and a one-year expiry. Put the
token where the script can read it.

### Use one

```console
$ curl https://app.example/api/notes \
  -H "Authorization: Bearer PERSONAL_TOKEN"
```

Your API sees it like any other token, with `user_id` set to `42`.

A personal access token is a credential. If it leaks, revoke it. A user can
take back their own tokens with just a session, see
[Your users' tokens](#your-users-tokens).

## Refresh tokens

An access token lasts 60 minutes. A refresh token lasts 14 days and gets you
a new pair without making the user sign in again.

### Refresh

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -u 1:YOUR_CLIENT_SECRET \
  -d grant_type=refresh_token \
  -d refresh_token=REFRESH_TOKEN
```

```json
{
  "access_token": "new-opaque-random-string",
  "token_type": "Bearer",
  "expires_in": 3600,
  "refresh_token": "new-opaque-random-string",
  "scope": "openid profile read"
}
```

What happens on the server: the old refresh token's row in
`oauth_refresh_tokens` is marked revoked, a new pair of rows appears (one in
`oauth_access_tokens`, one in `oauth_refresh_tokens`), and the new refresh
token's row records the old one as the token it replaced. Every refresh rotates
the token, the old one stops working.

### Reuse means theft

If a refresh token shows up twice, the server assumes it was stolen and
revokes the whole token family: every access and refresh token from that
original login gets marked revoked in their tables, and the user has to sign in
again. An event lands in `oauth_audit_log` saying the family was revoked on
reuse.

There's a 10-second grace window for the race where two requests use the same
token at once (a retry, or a client that fired twice). Inside the window, a
rotation from the already-issued successor is accepted. Outside it, reuse is
treated as theft.

### A replayed code revokes the pair

If an authorization code shows up twice, the server assumes it was stolen
and revokes the tokens the code issued: the code row records the token
family it minted, so a second presentation — by the same client or a
different one — revokes the whole family and records
`auth_code_replay_detected` in the audit trail, then answers
`invalid_grant` as before. A legitimate client that retries an exchange
it did not get a response to will revoke its own tokens, so do not retry
a code exchange blindly.

### Log out everywhere

To kill every token for a user, all clients, all sessions, mark them all
revoked:

```rust
passport.revoke_all_for_user(42).await?;
```

To kill one family (one login):

```rust
passport.revoke_family("family-id").await?;
```

## Protecting your API

### The middleware

Put `authenticate_with_passport` on the routes that need a token:

```rust
use rupirate_passport::{authenticate_with_passport, AccessToken};
use laravel::http::Request;

route
    .get("/api/notes", list_notes)
    .middleware(authenticate_with_passport);
```

Every request to that route now goes through the middleware first. It reads
the `Authorization: Bearer ...` header, looks the token up in
`oauth_access_tokens` by its SHA-256, and checks it's not revoked and not
expired. A request without a valid bearer token gets a 401. A DPoP-bound token
sent as a plain `Bearer` token also gets a 401. Use `require_passport_dpop`
for those routes instead (see [PAR + DPoP](#par-dpop)).

### Read the token in a handler

The middleware puts the checked `AccessToken` in the request extensions:

```rust
use laravel::http::{Request, Response};
use rupirate_passport::AccessToken;

pub async fn list_notes(request: Request) -> laravel::Result<Response> {
    let token = request
        .extension::<AccessToken>()
        .expect("middleware guarantees a token");

    match token.user_id {
        Some(user_id) => {
            // A user token. Load their notes.
            // STUB: replace with your app's query, returning a Response.
            // list_notes_for(user_id: i64) -> laravel::Result<Response>
            list_notes_for(user_id).await
        }
        None => {
            // A client-credentials token: no user. Decide what a service
            // may see, and do not treat None as user 0.
            // STUB: replace with your app's query, returning a Response.
            // list_public_notes() -> laravel::Result<Response>
            list_public_notes().await
        }
    }
}
```

`user_id` is `None` for client-credentials tokens. Don't use
`token.user_id.unwrap_or(0)`: there is no user `0`, and treating a service
token as a user is a privilege bug.

### Check scopes

```rust
use rupirate_passport::require_passport_scope;

route
    .post("/api/notes", create_note)
    .middleware(authenticate_with_passport)
    .middleware(require_passport_scope("write".to_string()));
```

A token without the `write` scope gets a 403. In a handler,
`token.token_can("read")` checks one scope and
`token.token_can_all(&["read", "write"])` checks several.

### Introspection

If your API runs on another server and can't read Passport's database, ask the
authorization server whether a token is valid:

```console
$ curl -X POST https://auth.example.com/oauth/introspect \
  -u 2:WORKER_SECRET \
  -d token=opaque-random-string
```

```json
{
  "active": true,
  "client_id": 1,
  "user_id": 42,
  "scope": "openid profile read",
  "exp": 1764800000,
  "token_type": "Bearer"
}
```

The server looks the token up in `oauth_access_tokens` and answers. A dead
token returns `{ "active": false }`. `client_id` and `user_id` are numbers, and
there is no `username` field. Introspection is rate-limited, see
[Security](#security).

A token only answers to the client it was issued to. A resource server that
needs to validate tokens issued to other clients must be marked as one:
set `resource_server` on the client (a field on `ClientOptions`, or
`set_client_resource_server(id, true)`). Cross-client introspection is
recorded in the audit trail. Note that the server does not check the
token's audience — the resource server must check the `aud` and `scope`
in the response itself before accepting a token.

### Revoke a token

```console
$ curl -X POST https://auth.example.com/oauth/revoke \
  -u 1:YOUR_CLIENT_SECRET \
  -d token=opaque-random-string
```

The token's row in `oauth_access_tokens` gets marked revoked, and an event
lands in `oauth_audit_log`. Revoking through this endpoint needs client
credentials. A user can also revoke their own tokens with just a session, see
[Your users' tokens](#your-users-tokens).

## Scopes on your API

Scopes are the permissions a client asks for. Say your app has notes: a client
might ask to read notes, or to create them. You define the list in config:

```console
PASSPORT_SCOPES=read,write
PASSPORT_SCOPE_DESCRIPTIONS="read=Read your data,write=Change your data"
```

The descriptions show on the consent screen, next to each scope.

When a client asks for an authorization code, it lists the scopes it wants in
the `scope` parameter. The user can uncheck scopes on the consent screen, and
the token carries only the ones they agreed to. Those scopes are stored on the
token's row in `oauth_access_tokens`, and your API checks them with
`require_passport_scope` or `token.token_can`.

You can limit which scopes a client may ask for with its `allowed_scopes`,
stored on the client's row in `oauth_clients`. The `openid` scope is never
blocked.

A scope can be a wildcard. `notes.*` covers `notes.read` and `notes.write`,
but not `billing.read` or `notes` itself. A bare `*` covers everything. A
client configured with `notes.*` may ask for any scope in that namespace, and
a token carrying `notes.*` passes a check for `notes.read`.

When a token request asks for no scope, the token gets the default scopes
(`PASSPORT_DEFAULT_SCOPES`, empty by default, so the token carries no scopes).

## PAR + DPoP

Use this for a high-security third-party app. PAR (Pushed Authorization
Requests) sends the authorize parameters to the server first, over an
authenticated back-channel, so they never show up in the browser URL. DPoP
binds the access token to a key the client holds, so a stolen token can't be
used from another device.

### Push the request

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

A row appears in `oauth_par_requests` with the parameters you pushed. The
`request_uri` works once and lives 60 seconds. Redirect the user to:

```
https://auth.example.com/oauth/authorize?request_uri=urn:ietf:params:oauth:request_uri:abc123&client_id=1
```

When the user lands on authorize, the server reads the parameters back out of
`oauth_par_requests`, deletes the row, and the rest of the flow is the same as
the web app. You can also pass a signed request object (`request=<JWT>`)
instead of plain parameters.

### Bind the token with DPoP

The client makes a keypair and proves it holds the private key with a `DPoP`
header on every token request. The server ties the access token to the public
key's thumbprint (`jkt`), that thumbprint is stored on the token's row in
`oauth_access_tokens`, and the proof's id lands in `oauth_dpop_jtis` so it
can't be replayed. A token shown without the matching proof gets turned away.

The response has `"token_type": "DPoP"` instead of `"Bearer"`, and
introspection carries the `cnf` claim with the bound `jkt`.

A proof is a JWT with a header and claims the server checks:

- Header: `typ` must be exactly `"dpop+jwt"`, `alg` must be `RS256` or `ES256`
  (and match the key type, EC must be P-256), and `jwk` must carry the public
  key, with no private-key members in it.
- Claims: `htm` is the HTTP method, `htu` is the request URL without query
  string or fragment, `iat` is when the proof was made, and `jti` is a random
  id used once. All four are required. `htm` and `htu` must match the request
  exactly. `iat` must be
  within 300 seconds in the past and 60 seconds in the future. A `jti` used
  twice gets turned away.
- `ath` is the hash of the access token, and it is only for resource requests.
  The server checks it when you show a token to an API, not at the token
  endpoint. If the server sent a `DPoP-Nonce`, you may include it as the
  `nonce` claim, but a proof without one is still accepted.
- A bad proof fails with `invalid_dpop_proof`: a 400 at the token endpoint,
  with a fresh `DPoP-Nonce` header, or a 401 with a `WWW-Authenticate: DPoP`
  header on a resource request.

Build a proof in Rust with `jsonwebtoken`, `base64`, `sha2`, and `rand`:

```toml
jsonwebtoken = "9"
serde = { version = "1", features = ["derive"] }
base64 = "0.22"
sha2 = "0.10"
rand = "0.8"
```

```rust
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use jsonwebtoken::{
    jwk::{AlgorithmParameters, CommonParameters, Jwk, RSAKeyParameters, RSAKeyType},
    Algorithm, EncodingKey, Header,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

#[derive(Serialize)]
struct DpopClaims {
    jti: String,
    htm: String,
    htu: String,
    iat: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    ath: Option<String>,
}

fn random_string() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn dpop_proof(
    private_pem: &str,
    n: &str,
    e: &str,
    htm: &str,
    htu: &str,
    access_token: Option<&str>,
) -> String {
    let header = Header {
        typ: Some("dpop+jwt".to_string()),
        alg: Algorithm::RS256,
        jwk: Some(Jwk {
            common: CommonParameters::default(),
            algorithm: AlgorithmParameters::RSA(RSAKeyParameters {
                key_type: RSAKeyType::RSA,
                n: n.to_string(),
                e: e.to_string(),
            }),
        }),
        ..Default::default()
    };

    // `ath` is only for resource requests. At the token endpoint, pass None.
    let ath = access_token
        .map(|token| URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes())));

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock before epoch")
        .as_secs() as i64;

    let claims = DpopClaims {
        jti: random_string(),
        htm: htm.to_string(),
        htu: htu.to_string(),
        iat: now,
        ath,
    };

    let key = EncodingKey::from_rsa_pem(private_pem.as_bytes()).expect("bad private key");
    jsonwebtoken::encode(&header, &claims, &key).expect("proof signing failed")
}
```

`n` and `e` are the base64url modulus and exponent of your public key, from
your keypair or your own JWKS. Use it like this:

```rust
// At the token endpoint, no `ath`.
let proof = dpop_proof(PRIVATE_PEM, N, E, "POST", "https://auth.example.com/oauth/token", None);

// At the API, `ath` is the hash of the access token.
let proof = dpop_proof(PRIVATE_PEM, N, E, "GET", "https://app.example/api/notes", Some("opaque-random-string"));
```

To call an API with a DPoP-bound token, use the `DPoP` scheme and a fresh
proof:

```console
$ curl https://app.example/api/notes \
  -H "Authorization: DPoP opaque-random-string" \
  -H "DPoP: eyJhbGciOiJFUzI1NiIsInR5cCI6ImRwb3Arand0In0...."
```

Protect the route with `require_passport_dpop` **instead of** the bearer
middleware, not after it:

```rust
route
    .get("/api/notes", list_notes)
    .middleware(require_passport_dpop);
```

A DPoP-bound token sent as a plain `Bearer` token gets a 401.

You can bind an authorization code to a key by passing `dpop_jkt`, the JWK
thumbprint, at authorize time. The code can then only be swapped with a proof
from that key. Or require DPoP per route with the middleware.

## Token exchange

Use this when one service has a token and needs a token for another service,
acting for the same user. Say your API calls a downstream service and hands it
a token scoped to that service.

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -u 2:WORKER_SECRET \
  -d grant_type=urn:ietf:params:oauth:grant-type:token-exchange \
  -d subject_token=USER_ACCESS_TOKEN \
  -d subject_token_type=urn:ietf:params:oauth:token-type:access_token \
  -d scope=read \
  -d resource=https://downstream.example
```

```json
{
  "access_token": "opaque-random-string",
  "token_type": "Bearer",
  "expires_in": 3600,
  "scope": "read",
  "resource": "https://downstream.example"
}
```

A new row appears in `oauth_access_tokens`. It carries only a subset of the
original scopes, and only for the `resource` you asked for.

The exchange has rules, and the server checks all of them:

- The requested scope must be a subset of the subject token's scopes. Ask for
  a scope the subject doesn't have and you get `invalid_scope`. Ask for no
  scope and the new token inherits the subject's scopes.
- The subject token must be live and unrevoked, and it must belong to the
  calling client. Its user, if it has one, must still be valid.
- A DPoP-bound subject token needs a DPoP proof from the same key. The new
  token is bound to the proof's key, or it inherits the subject's binding when
  no proof is given.
- `subject_token_type`, `actor_token_type`, and `requested_token_type` must all
  be the access-token URN (`urn:ietf:params:oauth:token-type:access_token`).
- The `resource` has to be in the server's allowed list
  (`PASSPORT_ALLOWED_RESOURCES`), or the request fails with `invalid_target`.
  If the subject token is already bound to a resource, the requested resource
  must be within it. Ask for none and the new token inherits the subject's
  resource.

You can also pass an `actor_token`, the token of the service doing the
passing. It must be a live access token too. The actor chain is stored on the
new token's row and shows up in introspection as `act`, so the downstream
service can see who passed it along. Without an `actor_token`, the new token
carries no `act` claim, and the subject's previous chain is not carried over
on its own.

## CIBA

Use this for passwordless or backchannel login: a client asks the server to
authenticate a user out of band, for example, by pushing a notification to the
user's phone, and the user approves there. The client polls until the user
decides.

### Start a CIBA request

```console
$ curl -X POST https://auth.example.com/oauth/bc-authorize \
  -u 1:YOUR_CLIENT_SECRET \
  -d scope=openid \
  -d login_hint=ada@example.com \
  -d client_notification_token=NOTIFICATION_TOKEN
```

```json
{
  "auth_req_id": "AUTH_REQ_ID",
  "expires_in": 600,
  "interval": 5
}
```

A row appears in `oauth_ciba_requests` with the auth request id. Your app
authenticates the user out of band. Register the hook that answers whether the
user approved:

```rust
use rupirate_passport::CibaDecision;

let passport = passport.with_ciba_authenticator(|request| async move {
    // STUB: look the user up by the login hint (for example, an email) and
    // check whether they approved the request in your app.
    // lookup_decision(login_hint: Option<&str>) -> Option<i64>
    match lookup_decision(request.login_hint.as_deref()).await {
        Some(user_id) => CibaDecision::Approve(user_id),
        None => CibaDecision::Pending,
    }
});
```

With no hook registered, the request stays pending until it runs out, the
server never makes up an approval.

### Poll for the token

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -d grant_type=urn:openid:params:grant-type:ciba \
  -d auth_req_id=AUTH_REQ_ID \
  -d client_id=1 \
  -d client_secret=YOUR_CLIENT_SECRET
```

While the user hasn't decided, you get `authorization_pending`. When they
approve, the CIBA row is deleted, token rows appear in `oauth_access_tokens`
and `oauth_refresh_tokens`, and you get a token pair. When they say no, you get
`access_denied`.

## Logout

### Set the logout URIs

Set them when the client registers, or later from code:

```console
$ curl -X POST https://auth.example.com/oauth/register \
  -d client_name=Web App \
  -d redirect_uris=https://app.example/callback \
  -d frontchannel_logout_uri=https://app.example/logout \
  -d backchannel_logout_uri=https://app.example/backchannel-logout \
  -d post_logout_redirect_uris=https://app.example/logged-out
```

Or from code with the service method:

```rust
let client = passport
    .set_client_logout_uris(
        1,
        Some("https://app.example/logout".into()),
        Some("https://app.example/backchannel-logout".into()),
        vec!["https://app.example/logged-out".into()],
    )
    .await?;
```

Each URI is checked like a redirect URI: `https`, or `http` on localhost, and
no fragment. `update_client` and `update_client_options` can't set them.

### RP-initiated logout

When the user signs out of your app, send them to the logout URL so the
authorization server knows too:

```
https://auth.example.com/oauth/logout
  ?id_token_hint=ID_TOKEN
  &post_logout_redirect_uri=https://app.example/logged-out
  &state=STATE
```

The server checks the `id_token_hint`, marks all of the user's tokens for
that client revoked in `oauth_access_tokens` and `oauth_refresh_tokens`, ends
the OP session, and redirects to `post_logout_redirect_uri`, but only if that
URI is registered for the client. An unregistered URI is ignored and the user
lands on a plain confirmation page.

### Front-channel logout

If the client registered a `frontchannel_logout_uri`, the server renders a page
with a hidden iframe for each logged-in session's URI, so the client app can
clear its own session cookie in the browser.

### Back-channel logout

If the client registered a `backchannel_logout_uri`, the server POSTs a signed
`logout_token` (a JWT) to it. Your app checks the signature against the JWKS,
checks the `sid` (session id) matches a session it holds, and clears it. No
browser is involved.

## Managing clients

### Create from code

```rust
let (client, secret) = passport
    .create_client("Web App", Some(42), &["https://app.example/callback".into()], false)
    .await?;
```

`create_client` returns the client and the plaintext secret. The secret is
shown once, then only its hash (or its encrypted form) lives in
`oauth_clients`. A public client has no secret:

```rust
let client = passport
    .create_public_client("Mobile App", Some(42), &["com.example.app:/callback".into()])
    .await?;
```

For per-client settings, use `create_client_with_options` (or
`create_public_client_with_options`):

```rust
use rupirate_passport::ClientOptions;

let (client, secret) = passport
    .create_client_with_options(
        "Web App",
        Some(42),
        &["https://app.example/callback".into()],
        false,
        ClientOptions {
            access_token_minutes: Some(30),
            refresh_token_minutes: None,
            allowed_scopes: Some(vec!["read".into()]),
            ..Default::default()
        },
    )
    .await?;
```

`ClientOptions` implements `Default`, so you only set the fields you want.

### List and update

```rust
let clients = passport.list_clients(42).await?;
let client = passport.find_client(1).await?; // None if there is no client 1

passport.update_client(1, Some("Web App".into()), None).await?;
```

`list_clients` reads the client's rows out of `oauth_clients`.
`update_client` changes the name and redirect URIs on the row. To change
per-client settings, token lifetimes or allowed scopes, use
`update_client_options`:

```rust
use rupirate_passport::ClientOptions;

passport
    .update_client_options(
        1,
        ClientOptions {
            access_token_minutes: Some(30),
            refresh_token_minutes: None,
            allowed_scopes: Some(vec!["read".into()]),
            ..Default::default()
        },
    )
    .await?;
```

`ClientOptions` implements `Default`, so you only set the fields you want to
change. `allowed_scopes` limits which scopes the client may ask for. `openid`
is never blocked.

### Rotate a secret

```rust
let new_secret = passport.rotate_client_secret(1).await?;
```

The old secret stops working right away. The hash on the client's row in
`oauth_clients` is replaced. Show the new secret once and store it.

### Dynamic registration

A third-party developer can register their own client without asking you:

```console
$ curl -X POST https://auth.example.com/oauth/register \
  -d client_name=Third-party app \
  -d redirect_uris=https://third.example/callback
```

```json
{
  "client_id": "4",
  "client_secret": "SECRET_SHOWN_ONCE",
  "client_id_issued_at": 1764796400,
  "client_secret_expires_at": 0,
  "registration_access_token": "REGISTRATION_TOKEN",
  "registration_client_uri": "https://auth.example.com/oauth/register/4"
}
```

Only `redirect_uris` is required. List fields are space- or comma-separated
strings. The `client_id` in the response is a string, not a number. A row
appears in `oauth_clients` for the new client, and a row in
`oauth_registration_tokens` holds the registration token. That token lets the
developer read, update, and delete their client at the
`registration_client_uri`. You can gate registration behind a token: set
`PASSPORT_REGISTRATION_REQUIRES_TOKEN=true` and
`PASSPORT_REGISTRATION_TOKEN=...`, and the request must carry
`Authorization: Bearer ...`.

## Your users' tokens

A user can see their own tokens and take them back, with just a session.
These are JSON endpoints, not HTML pages. Your app builds its own settings
UI on top of them.

List the user's tokens, personal access tokens and tokens issued to clients
for this user, with scopes and expiry:

```console
$ curl https://auth.example.com/oauth/tokens
```

Revoke one:

```console
$ curl -X POST https://auth.example.com/oauth/tokens/{id}/revoke
```

List the apps the user authorized, with the scopes granted and when:

```console
$ curl https://auth.example.com/oauth/authorized-apps
```

Take back everything a client got for this user:

```console
$ curl -X POST https://auth.example.com/oauth/authorized-apps/{client_id}/revoke
```

That revokes every token for that user and client. The service methods are
`list_user_tokens`, `revoke_user_token`, `list_authorized_clients`, and
`revoke_tokens_for_user_client`.

## Admin and audit

### The admin API

Four read-only endpoints, gated by a flag **and** a token. Both have to be set,
or the endpoints stay off:

```console
PASSPORT_ADMIN_API=true
PASSPORT_ADMIN_TOKEN=ADMIN_TOKEN
```

```console
$ curl https://auth.example.com/oauth/admin/clients \
  -H "Authorization: Bearer ADMIN_TOKEN"
$ curl https://auth.example.com/oauth/admin/tokens \
  -H "Authorization: Bearer ADMIN_TOKEN"
$ curl https://auth.example.com/oauth/admin/stats \
  -H "Authorization: Bearer ADMIN_TOKEN"
$ curl https://auth.example.com/oauth/admin/audit \
  -H "Authorization: Bearer ADMIN_TOKEN"
```

Each one reads out of the database, clients from `oauth_clients`, tokens from
`oauth_access_tokens`, events from `oauth_audit_log`, and returns JSON. The
admin API is read-only. There is no endpoint to create, revoke, or disable a
client through it. Use the service methods (`create_client`,
`revoke_client`) from your own code instead.

### The audit trail

Every important event goes into `oauth_audit_log`: client created, token
issued, token revoked, consent given, consent revoked, family revoked on reuse,
client revoked, token family revoked, and all of a user's tokens revoked.
Read it from code:

```rust
use rupirate_passport::AuditFilter;

let events = passport
    .list_audit_events(
        AuditFilter {
            event: Some("refresh_reuse_detected".into()),
            client_id: None,
            user_id: Some(42),
        },
        50,
    )
    .await?;
```

Or from the command line:

```console
$ laravel passport:audit
```

It prints the 20 most recent events, one line each. It takes no flags. To
filter by event, client, or user, use `list_audit_events` from code.

## JWT access tokens

By default, access tokens are opaque random strings. You can switch to RS256
JWTs:

```console
PASSPORT_ACCESS_TOKEN_FORMAT=jwt
```

The token is a signed JWT with `jti` set to the token row id. The row is still
written to `oauth_access_tokens`, so revoking works just the same. Checking
accepts both shapes no matter what this is set to, so you can switch without
breaking tokens already out there. You must still check the row on every
request, see [Security](#security).

A JWT access token carries `iss`, `sub`, `aud`, `exp`, `iat`, `jti`, `scope`,
and `client_id`. A DPoP-bound token also carries `cnf` with the bound key
thumbprint.

### JWT client auth

A confidential client can prove itself at the token endpoint with a signed JWT
instead of a secret. Two methods work:

- **`private_key_jwt`**: the client signs a JWT with its private key (RS256
  or ES256). The server checks it against the client's registered JWKS
  (`jwks_uri` or inline `jwks`). This is the one to use.
- **`client_secret_jwt`**: the client signs a JWT with its secret as the HMAC
  key (HS256).

`client_secret_jwt` works when the server can use the raw secret as the HMAC
key. That needs the secret stored encrypted, not hashed. Set a 32-byte key:

```console
PASSPORT_SECRET_ENCRYPTION_KEY=$(openssl rand -base64 32)
```

With the key set, new secrets are stored AES-256-GCM-encrypted, and the raw
secret becomes the HMAC key, so a standard client signing with the raw secret
works. Without the key, `client_secret_jwt` is not advertised, see
[Security](#security). Secrets stored as hashes before you set the key keep
working for basic and post auth, but not for `client_secret_jwt`. Rotate them
after enabling encryption. Losing the encryption key means rotating every
secret stored encrypted with it.

Register a client's JWKS:

```rust
passport
    .set_client_jwks(1, Some("https://app.example/.well-known/jwks.json".into()), None)
    .await?;
```

The JWKS location is stored on the client's row in `oauth_clients`. Then prove
yourself with a JWT assertion:

```console
$ curl -X POST https://auth.example.com/oauth/token \
  -d grant_type=client_credentials \
  -d client_id=1 \
  -d client_assertion_type=urn:ietf:params:oauth:client-assertion-type:jwt-bearer \
  -d client_assertion=CLIENT_SIGNED_JWT
```

The assertion has to be single-use, its id lands in
`oauth_client_assertion_jtis` so it can't be replayed, short-lived, and
addressed to the token endpoint (`aud` is the token URL).

## Step-up auth and consent

### Prompt, max_age, and acr

- `prompt=login` forces a fresh sign-in. `prompt=consent` forces the consent
  screen. `prompt=none` never shows a page and fails with `login_required` or
  `consent_required` instead. `prompt=select_account` asks the user to pick an
  account.
- `max_age=300` wants the user's `auth_time` to be within the last 300
  seconds.
- `acr_values` asks for an authentication context, like
  `urn:mace:incommon:iap:gold`. Your app supplies the `acr` and `amr` claims
  through the auth-context hook, see [Hooks](#hooks).

### Pairwise subjects

By default, every client sees the same `sub` for a user. For privacy, you can
give each client a different `sub` for the same user:

```console
PASSPORT_SUBJECT_TYPE=pairwise
```

The pairwise `sub` comes from the user id and the sector, the client's
`sector_identifier_uri`, or the host of its first redirect URI.

### Per-scope consent and remember-consent

The consent screen lists each requested scope with its description and a
checkbox. The user can uncheck scopes. The consent is remembered: a row lands
in `oauth_consents`, and the next time the same client asks for the same
scopes, the screen is skipped. A user can take a consent back, which deletes
the row:

```console
$ curl -X POST https://auth.example.com/oauth/consent/revoke \
  -d client_id=1
```

This endpoint needs the user's session.

## Hooks

Hooks are how your app plugs its own logic into Passport. They live on the
`Passport` service. The provider builds the service itself, so you resolve it
once at boot and call the `set_*` methods:

```rust
use laravel::Application;
use rupirate_passport::Passport;
use serde_json::json;

Application::configure()
    .booted(|app| async move {
        let passport = app.resolve::<Passport>().await?;

        passport.set_userinfo_claims(|user_id| async move {
            // STUB: load the user from your database and return their claims.
            // `sub` is always added by the server and wins over anything
            // returned here.
            // load_user(user_id: i64) -> User { name: String, email: String }
            let user = load_user(user_id).await;
            json!({
                "name": user.name,
                "email": user.email,
            })
        });

        Ok(())
    });
```

If you build the service by hand, use the `with_*` versions instead:

```rust
let passport = Passport::new(config)
    .with_userinfo_claims(|user_id| async move {
        json!({ "name": "Ada Lovelace" })
    });
```

There are four hooks:

- **`set_userinfo_claims` / `with_userinfo_claims`**: claims for the UserInfo
  endpoint. Without a hook, UserInfo returns only `sub`, because the
  framework's user exposes only an id. A claim is released only for a
  scope the token carries (`profile` for `name`, `email` for `email`),
  and a claim with no standard mapping is dropped — the hook cannot
  smuggle custom claims into UserInfo.
- **`set_auth_context_claims` / `with_auth_context_claims`**: the `acr` and
  `amr` claims for step-up auth. Return a JSON object like
  `{ "acr": "urn:mace:incommon:iap:gold", "amr": ["pwd"] }`.
- **`set_ciba_authenticator` / `with_ciba_authenticator`**: answers CIBA
  requests with `CibaDecision::Approve(user_id)`, `CibaDecision::Deny`, or
  `CibaDecision::Pending`. See [CIBA](#ciba).
- **`set_user_validator` / `with_user_validator`**: checks whether a user is
  still valid, called with the user id. It runs at authorize, refresh, token
  exchange, device and CIBA approval, and introspection. Return `false` for a
  suspended or deleted user, and the request fails: refresh and exchange fail
  with `invalid_grant`, introspection returns `active: false`. Without a hook,
  there is no check.

## Configuration

Everything below is set in your app's config or an environment variable.

| Key | Env var | Default | Meaning |
|---|---|---|---|
| `routes` | `PASSPORT_ROUTES` | `true` | Register the package's routes under `prefix` |
| `prefix` | `PASSPORT_PREFIX` | `"/oauth"` | URL prefix of the package's routes |
| `login_url` | `PASSPORT_LOGIN_URL` | `"/login"` | Where the authorize screen sends guests to log in |
| `access_token_minutes` | `PASSPORT_ACCESS_TOKEN_MINUTES` | `60` | Access token lifetime, minutes |
| `refresh_token_minutes` | `PASSPORT_REFRESH_TOKEN_MINUTES` | `20160` | Refresh token lifetime, minutes (14 days) |
| `auth_code_minutes` | `PASSPORT_AUTH_CODE_MINUTES` | `10` | Authorization code lifetime, minutes |
| `personal_token_minutes` | `PASSPORT_PERSONAL_TOKEN_MINUTES` | `525600` | Personal access token lifetime, minutes (1 year) |
| `scopes` | `PASSPORT_SCOPES` | empty | Scopes tokens may carry, comma-separated; empty means no scopes |
| `pkce_mode` | `PASSPORT_PKCE_MODE` | `"public"` | Which clients must use PKCE: `public`, `all`, or `off` |
| `refresh_reuse_grace_seconds` | `PASSPORT_REFRESH_REUSE_GRACE_SECONDS` | `10` | Grace window where presenting a rotated refresh token rotates from the successor and issues a fresh pair instead of revoking the family; `0` means strict |
| `refresh_reuse_revokes_family` | `PASSPORT_REFRESH_REUSE_REVOKES_FAMILY` | `true` | Whether rotated-refresh-token reuse revokes the whole family |
| `token_rate_limit_per_minute` | `PASSPORT_TOKEN_RATE_LIMIT_PER_MINUTE` | `60` | Requests per minute; `0` disables it (see [Security](#security) for how the limit is keyed) |
| `issuer` | `PASSPORT_ISSUER` | `"http://localhost:8000"` | Issuer (`iss`) of ID and JWT access tokens, and the discovery base URL; set it to your app's base URL in production |
| `jwt_private_key_pem` | `PASSPORT_JWT_PRIVATE_KEY_PEM` | empty | PEM of the RSA private key (PKCS#8 or PKCS#1) signing ID tokens and JWT access tokens; empty means an ephemeral keypair |
| `jwt_public_key_pem` | `PASSPORT_JWT_PUBLIC_KEY_PEM` | empty | PEM of the RSA public key verifying tokens; only needed when the private key lives somewhere else |
| `jwt_additional_public_keys_pem` | `PASSPORT_JWT_ADDITIONAL_PUBLIC_KEYS_PEM` | empty | Extra RSA public keys for rotation, as a JSON array of PEM strings or PEM blocks joined with newlines; published in the JWKS |
| `secret_encryption_key` | `PASSPORT_SECRET_ENCRYPTION_KEY` | empty | Base64 32-byte key encrypting client secrets at rest (AES-256-GCM) so `client_secret_jwt` can use the raw secret as its HMAC key; empty means SHA-256 hashes and `client_secret_jwt` is not advertised |
| `default_scopes` | `PASSPORT_DEFAULT_SCOPES` | empty | Scopes granted when a token request asks for none; empty means no scopes |
| `access_token_format` | `PASSPORT_ACCESS_TOKEN_FORMAT` | `"opaque"` | `opaque` (random strings) or `jwt` (RS256 JWTs, still recorded in `oauth_access_tokens` so revocation works) |
| `device_code_minutes` | `PASSPORT_DEVICE_CODE_MINUTES` | `10` | Device authorization (RFC 8628) lifetime, minutes |
| `device_verification_uri` | `PASSPORT_DEVICE_VERIFICATION_URI` | `"{prefix}/device"` | Verification URI shown during the device flow; `{prefix}` is replaced with the package prefix |
| `par_request_seconds` | `PASSPORT_PAR_REQUEST_SECONDS` | `60` | Pushed authorization request (RFC 9126) lifetime, seconds |
| `subject_type` | `PASSPORT_SUBJECT_TYPE` | `"public"` | OIDC subject type: `public` (`sub` is the user id) or `pairwise` (a different `sub` per client) |
| `scope_descriptions` | `PASSPORT_SCOPE_DESCRIPTIONS` | empty | `scope=description` pairs, comma-separated; shown on the authorize page next to each scope's checkbox |
| `allowed_resources` | `PASSPORT_ALLOWED_RESOURCES` | empty | Resource indicators (RFC 8707) clients may ask for, comma-separated; empty means any `resource` parameter gets turned away with `invalid_target` |
| `registration_requires_token` | `PASSPORT_REGISTRATION_REQUIRES_TOKEN` | `false` | Whether dynamic registration (RFC 7591) requires a bearer token |
| `registration_token` | `PASSPORT_REGISTRATION_TOKEN` | empty | Bearer token gating dynamic registration when the above is `true` |
| `admin_api` | `PASSPORT_ADMIN_API` | `false` | Whether the admin API (`{prefix}/admin/*`) is enabled; it also needs `admin_token` |
| `admin_token` | `PASSPORT_ADMIN_TOKEN` | empty | Bearer token gating the admin API |

Change a lifetime and the next token issued uses the new value. Tokens already
out there keep theirs.

### Rotate the signing key

To rotate, add the new key first, then retire the old one:

```rust
// 1. Add the new key. It becomes the current signing key at once, and its
// kid appears in the JWKS. The old key stays in the JWKS too.
let new_kid = passport.add_signing_key(NEW_PRIVATE_PEM)?;
let current = passport.current_signing_kid()?;
assert_eq!(current, new_kid);

// 2. Wait until every token the old key signed has expired. Access tokens
// live `access_token_minutes` (60 minutes by default), ID tokens are
// short-lived, and refresh tokens are never signed, so they don't matter
// here.

// 3. Retire the old key. Tokens signed with it stop verifying.
let retired = passport.retire_signing_key(OLD_KID)?;
```

You can't retire the last key. The server must always have a signing key.

A key added or retired this way lives only in the running process: it is
lost on restart and is not shared with other instances. For a real
rotation, change the config instead — set `PASSPORT_JWT_PRIVATE_KEY_PEM`
to the new key and put the old key's public PEM in
`PASSPORT_JWT_ADDITIONAL_PUBLIC_KEYS_PEM`, then restart (every instance,
with the same values).


## Testing

Use `acting_as` to test a protected route. It mints a real token for a user
and returns the token string:

```rust
let token = passport
    .acting_as(42, &["read".into()])
    .await?;

// Send the request with:
// Authorization: Bearer {token}
```

The token is a real row in `oauth_access_tokens`, so your route sees a real
token. The helper creates a personal access client called `acting_as` the
first time it runs and reuses it after that. It is test-only. Never call it
from application code, a production route that mints tokens without
authorization is an open door.

You can also test with a real flow. Create a client and a user, then call the
service directly:

```rust
use rupirate_passport::{Passport, PassportConfig};

let passport = Passport::new(PassportConfig::default());
let (client, _secret) = passport
    .create_client("Test", None, &[], false)
    .await?;

let token = passport
    .client_credentials(&client, &["read".into()])
    .await
    .map_err(|e| laravel::Error::msg(e.to_string()))?;

// Send the request with:
// Authorization: Bearer {token.access_token}
```

The calls above write the same rows a real flow would: a client row in
`oauth_clients` and a token row in `oauth_access_tokens`. Your route sees a
real token.

For unit tests, call the `Passport` methods directly (`create_client`,
`client_credentials`, `personal_access_token`) and check the returned
`TokenPair` and `AccessToken`.

## Security

Use HTTPS in production. Tokens and codes in a URL or a header are bearer
credentials. Over plain HTTP anyone on the network can read them.

Set a signing key. Without `PASSPORT_JWT_PRIVATE_KEY_PEM`, Passport makes an
ephemeral key on first use, which changes every restart and kills outstanding
ID tokens and JWTs.

Set the issuer. ID tokens carry it. If it's still `http://localhost:8000` in
production, other servers will turn them away.

> **Warning:** never put a client secret in the browser. Only your server
> sends it. A secret in a mobile app or SPA can be pulled out. Use a public
> client with PKCE instead, or DPoP.

Always use PKCE. It's required for public clients and a good idea for
confidential ones. It stops code interception.

> **Warning:** when a user changes their password, revoke all their tokens.
> A stolen refresh token survives a password change unless you kill it:
>
> ```rust
> passport.revoke_all_for_user(42).await?;
> ```

> **Note:** JWT access tokens are still checked against the database.
> Passport writes a row for every token, even JWTs, and checks it on every
> request. A revoked JWT gets turned away. A setup that checks JWTs without
> looking at revocation would accept a revoked token. Don't do that.

> **Note:** `client_secret_jwt` needs `PASSPORT_SECRET_ENCRYPTION_KEY` set,
> or it is not advertised. Without the key, a standard client signing with
> the raw secret will fail, because the server only has the SHA-256 hash of
> it. See [JWT client auth](#jwt-client-auth).

Redirect URIs must match exactly. A redirect URI has to be `https`, or `http`
on localhost, and it must not have a fragment. The authorize flow turns away
any URI that isn't registered exactly, trailing slash included.

Token responses carry `Cache-Control: no-store`, so browsers and proxies
don't cache them.

Secrets and tokens are compared in constant time, so an attacker can't learn
them by timing the comparison. The authorize page escapes every value it
prints, so a crafted client name can't inject HTML.

Rate limiting is keyed by the client IP address. No client id is in the key,
so different clients behind one IP share a bucket, and one client from
different IPs gets separate buckets. The token, revoke, introspect,
device-code, PAR, register, and CIBA routes are throttled at
`token_rate_limit_per_minute` (60 by default), and they share one counter. A
stolen client id can't be brute-forced without limit. Over the limit, the
server answers 429 with a `Retry-After` header.

Refresh-token reuse revokes the family. If a refresh token shows up twice,
every token from that login is revoked. That's by design, see
[Refresh tokens](#refresh-tokens). Replaying an authorization code does
the same to the pair the code issued.

The atomic exchange and rotation are enforced in the database, and the race
tests pass on both SQLite and Postgres.

Gate registration and the admin API. Dynamic registration is open by default.
If you don't want strangers making clients, set
`registration_requires_token`. The admin API needs both `admin_api=true` and an
`admin_token`, or it stays off.

Run behind a reverse proxy with the real client IP. Rate limiting and the audit
trail use the client IP. If the proxy doesn't forward it, every request looks
like it came from the proxy.

## Production checklist

- HTTPS everywhere, with HSTS.
- `PASSPORT_ISSUER` set to your real base URL.
- `PASSPORT_JWT_PRIVATE_KEY_PEM` set to a key you control. Keep the key out of
  the repository. Rotate it on a schedule, see
  [Rotate the signing key](#rotate-the-signing-key).
- When a user changes their password, revoke all their tokens with
  `revoke_all_for_user`, see [Security](#security).
- Reverse proxy forwards the real client IP.
- `laravel passport:purge` on a schedule (daily is enough). It deletes expired
  rows from `oauth_access_tokens`, `oauth_refresh_tokens`, `oauth_auth_codes`,
  `oauth_device_codes`, and the rest.
- Dynamic registration gated (`registration_requires_token`), or the
  registration routes turned off.
- Admin API gated with `admin_api` and `admin_token`, or left off.
- `PASSPORT_SCOPES` and `PASSPORT_SCOPE_DESCRIPTIONS` set to the scopes you
  actually use.
- Error pages don't leak stack traces or token values.

## Troubleshooting

**I get `invalid_grant` when swapping a code.**

The usual causes, in order: the `redirect_uri` doesn't match the registered
one exactly, trailing slash included; the `code_verifier` isn't the one that
made the `code_challenge`; the code was already used or ran out (10 minutes,
single-use, the code is marked revoked either way).

**I get `invalid_client`.**

The client id or secret is wrong, or the client is revoked. If you're using
HTTP Basic auth, check the `client_id:client_secret` pair. If the client was
made without `--show-secret`, the secret was never shown. Rotate it.

**The state doesn't match in my callback.**

The `state` your app sent has to match the one in the callback. If your session
was lost between the two, a different domain, or a cookie that didn't survive
the redirect, the check fails. Keep the state in a cookie that survives the
round trip.

**The user goes to the login page in a loop.**

The authorize endpoint needs a session. If your login page sends the user back
to authorize without making a session, it loops. Check that sign-in actually
makes the session before redirecting.

**My ID token gets rejected by another server.**

Check the issuer (`iss` has to be your real domain), the signature (the JWKS
at `/.well-known/jwks.json`), and that the signing key didn't rotate. An
ephemeral key changes every restart. Set `PASSPORT_JWT_PRIVATE_KEY_PEM`.

**The token endpoint returns 429.**

You hit the rate limit (60 per minute, keyed by IP address). Back off and try
again. If your clients really need more, raise
`PASSPORT_TOKEN_RATE_LIMIT_PER_MINUTE`. See [Security](#security) for how the
limit is keyed.

## Reference

### Routes

All routes live under the prefix (`/oauth` by default) and are only registered
when `routes` is `true`. The well-known endpoints are the exception, they sit
at the root.

| Method | Path | Auth |
|---|---|---|
| GET | `/oauth/authorize` | Session (`Authenticate`) |
| POST | `/oauth/authorize` | Session (`Authenticate`) |
| GET | `/oauth/device` | Session (`Authenticate`) |
| POST | `/oauth/device` | Session (`Authenticate`) |
| GET | `/oauth/logout` | None (the `id_token_hint` identifies the session) |
| GET | `/oauth/check_session` | None |
| POST | `/oauth/consent/revoke` | Session (`Authenticate`) |
| GET | `/oauth/tokens` | Session (`Authenticate`) |
| POST | `/oauth/tokens/{id}/revoke` | Session (`Authenticate`) |
| GET | `/oauth/authorized-apps` | Session (`Authenticate`) |
| POST | `/oauth/authorized-apps/{client_id}/revoke` | Session (`Authenticate`) |
| POST | `/oauth/token` | Client auth, throttled |
| POST | `/oauth/revoke` | Client auth, throttled |
| POST | `/oauth/introspect` | Client auth, throttled |
| POST | `/oauth/device/code` | Client auth, throttled |
| POST | `/oauth/par` | Client auth, throttled |
| GET | `/.well-known/jwks.json` | None |
| GET | `/.well-known/openid-configuration` | None |
| GET | `/.well-known/oauth-authorization-server` | None |
| GET | `/oauth/userinfo` | Bearer token (checked in the handler) |
| POST | `/oauth/userinfo` | Bearer token (checked in the handler) |
| POST | `/oauth/register` | Throttled (and a bearer token if registration is gated) |
| POST | `/oauth/bc-authorize` | Client auth, throttled |
| GET | `/oauth/register/{client_id}` | Registration token (checked in the handler) |
| PUT | `/oauth/register/{client_id}` | Registration token (checked in the handler) |
| DELETE | `/oauth/register/{client_id}` | Registration token (checked in the handler) |
| GET | `/oauth/admin/clients` | Admin token (checked in the handler) |
| GET | `/oauth/admin/tokens` | Admin token (checked in the handler) |
| GET | `/oauth/admin/stats` | Admin token (checked in the handler) |
| GET | `/oauth/admin/audit` | Admin token (checked in the handler) |

### Token endpoint grants

| Grant | `grant_type` | Needs |
|---|---|---|
| Authorization code | `authorization_code` | `code`, `redirect_uri`, client auth, `code_verifier` (PKCE) |
| Refresh token | `refresh_token` | `refresh_token`, client auth |
| Client credentials | `client_credentials` | Client auth |
| Device code | `urn:ietf:params:oauth:grant-type:device_code` | `device_code`, client auth |
| Token exchange | `urn:ietf:params:oauth:grant-type:token-exchange` | `subject_token`, `subject_token_type`, client auth |
| CIBA | `urn:openid:params:grant-type:ciba` | `auth_req_id`, client auth |

### Errors

| Error | HTTP status | Meaning |
|---|---|---|
| `invalid_client` | 401 | The client id or secret is wrong, or the client is revoked |
| `invalid_grant` | 400 | The code, refresh token, or subject token is unknown, revoked, or expired |
| `invalid_scope` | 400 | A requested scope is not allowed for this client or token |
| `unsupported_grant_type` | 400 | The `grant_type` is not one Passport supports |
| `unsupported_response_type` | 400 | The `response_type` is not one Passport supports |
| `invalid_request` | 400 | A required parameter is missing or malformed |
| `unauthorized_client` | 400 | The client is not allowed this grant or flow |
| `authorization_pending` | 400 | Device code or CIBA: the user has not decided yet |
| `slow_down` | 400 | Device code or CIBA: polling too fast, wait longer |
| `expired_token` | 400 | Device code or CIBA: the code or request ran out |
| `access_denied` | 400 | The user said no |
| `invalid_dpop_proof` | 400 | The DPoP proof is missing, malformed, or for the wrong key |
| `invalid_target` | 400 | The `resource` is not in the allowed list |
| `unsupported_token_type` | 400 | The token type is not one Passport supports |
| `server_error` | 500 | A storage or server failure |
| Rate limited | 429 | Too many requests; the response carries `Retry-After` |
| `login_required`, `consent_required` | Redirect | `prompt=none` and the user is not signed in or has not agreed; returned as a redirect back to the client, not a JSON body |

### Commands

| Command | Flags | Meaning |
|---|---|---|
| `passport:client` | `--name` (required), `--redirect` (repeatable), `--personal`, `--user`, `--show-secret` | Create a client |
| `passport:token` | `--user` (required), `--client` (required), `--name` (required), `--scope`, `--show-token` | Create a personal access token |
| `passport:purge` | None | Delete expired auth codes and expired or revoked tokens |
| `passport:audit` | None | Print the 20 most recent audit events |

`passport:client` has no `--public` flag. A public client is made through
dynamic registration with `token_endpoint_auth_method` set to `none`, or from
code with `create_public_client`.

## Coming from Laravel Passport

If you used `laravel/passport` in PHP, the ideas map like this:

| Laravel Passport (PHP) | Passport (Rust) |
|---|---|
| `Passport::tokensExpireIn()` | `PASSPORT_ACCESS_TOKEN_MINUTES` |
| `Passport::refreshTokensExpireIn()` | `PASSPORT_REFRESH_TOKEN_MINUTES` |
| `Passport::personalAccessTokensExpireIn()` | `PASSPORT_PERSONAL_TOKEN_MINUTES` |
| `Passport::tokensCan([...])` | `PASSPORT_SCOPES` |
| `Passport::actingAs($user, $scopes)` | `acting_as(user_id, scopes)` (test-only) |
| `Passport::routes()` | `routes = true` in config |
| `Passport::hashClientSecrets()` | Secrets are hashed by default, AES-256-GCM-encrypted when `PASSPORT_SECRET_ENCRYPTION_KEY` is set |
| `HasApiTokens` trait | `personal_access_token()` on the service |
| `CheckClientCredentials` middleware | `authenticate_with_passport` |
| `CheckScopes` middleware | `require_passport_scope()` |
| `artisan passport:client` | `laravel passport:client` |
| `artisan passport:keys` | `PASSPORT_JWT_PRIVATE_KEY_PEM` |
| `artisan passport:purge` | `laravel passport:purge` |
| `skipsAuthorization()` | `skip_consent` on the client (first-party only) |

The biggest difference: there are no Eloquent models and no Blade views. Your
app gives us the login page and the user model; Passport gives you the OAuth2
server. The tables above take the place of Passport's PHP tables, and hooks
take the place of the PHP callbacks.

## Upgrade

The crate is named `rupirate-passport` today. Install it from a local checkout
of <https://github.com/SaadMajeed565/Larust> with a path dependency. Do not
publish anything that depends on it yet.

The planned brand rename will change the crate name and the `rupirate_passport`
module path. The API won't change, only the name. When the rename lands,
update your `Cargo.toml` and your `use` statements.
