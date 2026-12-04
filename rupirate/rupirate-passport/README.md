# rupirate-passport

An OAuth2 authorization server for Laravel Rust. It is the laravel/passport idea, in Rust.

Your app is the authorization server. Another app, the client, asks your users for permission, and your app hands it tokens. This crate does the server side: clients, authorization codes with PKCE, refresh tokens, personal access tokens, scopes, revocation, and introspection. It also speaks OpenID Connect, device flow, PAR, and DPoP. The password grant and the implicit grant are not in here, on purpose.

The full guide, with every flow walked through step by step, is in [DOCUMENTATION.md](https://github.com/SaadMajeed565/Larust/blob/main/rupirate/rupirate-passport/DOCUMENTATION.md). This README is the short version. It gets you running.

## Install

Add the crate to your app:

```toml
[dependencies]
rupirate-passport = { path = "../rupirate/rupirate-passport" }
```

> **On crates.io.** Install with `rupirate-passport = "0.1.1"`, or from a local checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above. The path is relative to your app's `Cargo.toml`. A brand rename is still planned, so the crate name may change in a future release. Version, edition, and license are set in this crate's `Cargo.toml`, so it publishes standalone with `cargo publish`.

Register the provider:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_passport::PassportServiceProvider);
})
```

Then run `migrate` once. The package ships 18 migration files for 13 tables: `oauth_clients`, `oauth_access_tokens`, `oauth_refresh_tokens`, `oauth_auth_codes`, `oauth_device_codes`, `oauth_par_requests`, `oauth_dpop_jtis`, `oauth_dpop_nonces`, `oauth_client_assertion_jtis`, `oauth_consents`, `oauth_registration_tokens`, `oauth_ciba_requests`, and `oauth_audit_log`.

## Quickstart

Say you run a notes app at auth.example.com, and another app at app.example wants to read a user's notes. That is the whole story of this crate. Server 1 is your notes app. Server 2 is the other app.

First, create a client for Server 2:

```console
$ laravel passport:client --name "My App" --redirect https://app.example/callback
Client ID: 1
Client secret: hidden (pass --show-secret to display it at creation)
```

The secret is shown once. It is never stored in plaintext. With no encryption key it is stored as a SHA-256 hash. With `secret_encryption_key` set it is stored AES-256-GCM-encrypted, so `client_secret_jwt` can use it.

Next, protect a route, and read the token in the handler:

```rust
use laravel::http::Request;
use rupirate_passport::{authenticate_with_passport, require_passport_scope, AccessToken};

route
    .get("/api/notes", notes)
    .middleware(authenticate_with_passport)
    .middleware(require_passport_scope("notes.read".to_string()));

pub async fn notes(request: Request) -> String {
    let token = request.extension::<AccessToken>().unwrap();
    // A client-credentials token has no user. Never read it as user 0.
    // Match on `user_id`: `Some(id)` is a user token, `None` is a client token.
    match token.user_id {
        Some(id) => format!("user {id}"),
        None => format!("client {}", token.client_id),
    }
}
```

To issue a token directly, for a script or a test, use a personal access token:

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

That is enough to start. The full guide walks through the authorization code flow, refresh, revocation, and every other flow the same way, with the same two servers.

## What it covers

All of this lives under `/oauth` by default, and all of it is in the full guide:

- Authorization codes with PKCE, client credentials, refresh tokens, and personal access tokens
- OpenID Connect: ID tokens, UserInfo, and discovery. UserInfo releases a claim only for a scope the token carries, and a DPoP-bound token needs a valid proof there.
- JWT access tokens, opt in with `access_token_format = "jwt"`
- Device authorization (RFC 8628), pushed authorization requests (RFC 9126), and DPoP sender-constrained tokens (RFC 9449)
- Token exchange (RFC 8693), JWT client auth (RFC 7523), JAR (RFC 9101), and rich authorization requests (RFC 9396)
- Dynamic client registration (RFC 7591/7592), logout, session management, pairwise subjects, and per-scope consent
- An admin JSON API, a persistent audit trail, and a verify-only feature for resource servers

The token, revoke, introspect, device-code, PAR, registration, and CIBA routes are rate-limited to 60 requests per minute by default. The authorize and device routes run behind the framework's `Authenticate` middleware, so a guest never reaches the consent screen.

## Config

Everything is set in code or in the environment. The defaults are sane: routes on, prefix `/oauth`, login `/login`, access tokens 60 minutes, refresh tokens 14 days, auth codes 10 minutes, personal tokens 1 year, no scopes configured, PKCE required for public clients, refresh-token reuse revokes the family after a 10-second grace window.

The full list of settings, with their env names and defaults, is in [DOCUMENTATION.md](https://github.com/SaadMajeed565/Larust/blob/main/rupirate/rupirate-passport/DOCUMENTATION.md#configuration). Two you will set first in production are `issuer` (your app's base URL) and `jwt_private_key_pem` (the RSA key that signs ID tokens and JWT access tokens). Without a key, an ephemeral key is generated at first use and rotates on every restart.

## Commands

```console
$ laravel passport:client --name "My App" --redirect https://app.example/callback
$ laravel passport:token --user 42 --client 1 --name api --show-token
$ laravel passport:purge
$ laravel passport:audit
```

`passport:client` prints the secret only with `--show-secret`. `passport:token` prints the token only with `--show-token`. `passport:purge` deletes expired auth codes and expired or revoked tokens. Run it on a schedule, daily is enough. `passport:audit` prints the 20 most recent audit events.

## Security

Three things to get right before you ship:

- Serve the authorize and token endpoints over TLS, always. Redirect URIs must be `https`, except `http` on `localhost` for local development. Native apps may use a reverse-domain scheme (`com.example.app:/callback`); bare schemes are rejected.
- Keep the token routes rate-limited. The default is 60 requests per minute per client IP.
- Run `passport:purge` on a schedule. A revoked refresh token is kept until it expires, because it is the tripwire that detects reuse, so purge never deletes one early.

Two more facts that shape the design. Refresh-token reuse revokes the whole family, after a short grace window for a client that retried and missed the new pair. Replaying an authorization code revokes the tokens it issued. And a failed code exchange does not burn the code, so a correct retry still works. The full security notes, with the rest of the defences, are in [DOCUMENTATION.md](https://github.com/SaadMajeed565/Larust/blob/main/rupirate/rupirate-passport/DOCUMENTATION.md#security).

## What it does not do

- No password grant and no implicit grant, by design.
- No mTLS (RFC 8705). The framework exposes only the socket address to handlers, so there is no TLS peer certificate to read. No fake version is implemented.
- No SAML2 bearer grant (RFC 7522). No XML canonicalization or XMLDSig crate exists in the registry this workspace builds from, and hand-rolled canonicalization risks accepting forgeries.
- No OIDC conformance claim. The suite needs a running server, and the testbed does not compile yet.
- Introspection is client-scoped: a token only answers to the client it was issued to, unless that client is marked as a resource server. The server does not check the token's audience — a resource server must check `aud` and `scope` in the response itself.

The full list, with the reasons, is in [DOCUMENTATION.md](https://github.com/SaadMajeed565/Larust/blob/main/rupirate/rupirate-passport/DOCUMENTATION.md#what-it-does-not-do).

## Full guide

[DOCUMENTATION.md](https://github.com/SaadMajeed565/Larust/blob/main/rupirate/rupirate-passport/DOCUMENTATION.md) is the complete guide: what OAuth2 is, the four roles, install, quickstart, every flow, hooks, config, routes, errors, commands, security, production checklist, troubleshooting, and testing. Start there when this README runs out.
