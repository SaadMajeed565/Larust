# Changelog

## 0.2.2 - 2026-12-05

Docs only, no code changed. README rewritten short to the two-file spec
and DOCUMENTATION.md created as a full Laravel-style guide, with file
references at the start of each section. The install snippets now say
0.2.2.

## 0.2.1 - 2026-12-05

Docs only, no code changed. The README is rewritten as a walkthrough:
one sign-in example carried end to end, five Concepts sections, and
six narrated steps. The Limitations section now states that Apple
Sign In is not included (planned 0.3.0) and that ID token `exp`,
`iat`, and `nonce` checks are a framework gap.

## 0.2.0 - 2026-12-04

- Facebook Graph API pin bumped from v19.0 (removed by Meta in May
  2026) to **v26.0**, as a named constant (`GRAPH_API_VERSION`) that
  the test suite asserts, so the next sunset is caught by a test.
- Facebook email is no longer marked verified: the `/me` response
  carries no `email_verified` field, so the profile's `email` now
  comes back empty for Facebook logins. A Facebook login never links
  an account by email on its own. (Behavior change, approved.)
- Login nonce (R-M1): every login now carries a per-login nonce in the
  session and a cookie, checked in constant time before the profile is
  fetched. A callback without the nonce, or with the wrong one, is a
  403 and the state is left unconsumed. Logins started before this
  check, and tests running against the social fake, skip it when the
  session holds no nonce.
- Facebook driver now uses the framework's no-redirect provider
  client (`Client::for_provider()`), so credentials only reach
  Facebook.
- Provider errors are no longer reflected: a provider error becomes a
  generic 502 ("the provider returned an error"); the provider's
  `error_description` is logged, never sent back.
- Login routes throttled: 60 requests a minute per client IP, their
  own bucket; over-limit requests get a 429.
- Audit logging through the `log` facade: logins, denials,
  invalid-state callbacks, and provider errors. Never the code, the
  state, or a token.
- Tests: the real login flow is now covered (dummy credentials plus
  the HTTP fake), Google and Facebook logins end to end, state and
  S256 PKCE wiring, the Graph API version, the unverified Facebook
  email, plus a red-team suite (forged callbacks, state reuse,
  wrong-provider callbacks, missing and wrong nonces, provider-error
  reflection, the throttle). Doctests are `no_run` compile-checked
  instead of ignored.
- Documented, not fixed in-crate: no stateless login mode (needs a
  framework change); `Socialite::drivers()` lists only the built-in
  providers plus the ones this package registers; one pending login
  per provider per session.
- Standalone publishing: explicit version, edition, and license in
  `Cargo.toml`, an include list, and `cargo publish --dry-run` passes.
  Not published yet.

## 0.1.0 - 2026-12-02

- Initial release.
- Socialite-style API (`Socialite::driver` / `redirect` / `user`) over
  the framework's social login (Google, GitHub, Microsoft built in).
- Facebook driver (Graph API `/me`, verified email, avatar).
- Ready-made routes `GET /auth/{provider}` and
  `GET /auth/{provider}/callback` (configurable prefix, disable with
  `SOCIALITE_ROUTES=false`); the default callback answers the profile
  as JSON, without tokens.
