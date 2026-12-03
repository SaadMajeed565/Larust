# Changelog

## 0.1.0 — 2026-12-02

- OAuth2 authorization server: clients (confidential and public),
  authorization codes with PKCE (`S256` and `plain`), the
  client-credentials grant, the refresh-token grant with rotation,
  and personal access tokens.
- Token storage in `oauth_clients`, `oauth_access_tokens`,
  `oauth_refresh_tokens`, and `oauth_auth_codes`; only SHA-256 hashes
  of tokens, codes, and secrets are stored.
- HTTP routes under `/oauth` by default: `GET/POST /oauth/authorize`
  (consent screen with a MiniJinja view), `POST /oauth/token`,
  `POST /oauth/revoke` (RFC 7009), `POST /oauth/introspect`
  (RFC 7662).
- Middleware: `authenticate_with_passport` (bearer token → validated
  `AccessToken` in the request extensions) and
  `require_passport_scope(scope)` (scope check on the token).
- Commands: `passport:client`, `passport:token`, `passport:purge`.
- Scopes are allow-listed in config; unknown scopes are
  `invalid_scope`. No password grant, by design.
