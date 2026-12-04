# Review notes for DOCUMENTATION.md

These notes are for the maintainer, not the reader. They record what the
correction pass changed and why, what could not be verified against the code,
and the decisions only the user can make. Nothing here belongs in the public
docs.

## Claims changed and why

### Contradictions

- "Tokens for scripts" and "Protecting your API" said users cannot revoke
  their own tokens with a session. That was wrong. "Your users' tokens"
  documents the session-based endpoints (`GET /oauth/tokens`,
  `POST /oauth/tokens/{id}/revoke`, and the authorized-apps pair). Both
  sections now link to "Your users' tokens".
- The Laravel comparison table said `actingAs` and `skipsAuthorization` are
  "Not built yet". Both exist now: `acting_as(user_id, scopes)` (test-only)
  and `skip_consent` on the client (first-party only). The table maps them.
  `hashClientSecrets` maps to hashed by default, AES-256-GCM-encrypted when
  `PASSPORT_SECRET_ENCRYPTION_KEY` is set.
- The admin section linked to "Open questions" for missing create/revoke/
  disable client endpoints. The admin API is read-only. The section now says
  so plainly and points at `create_client` / `revoke_client` from code. The
  dangling link is gone.
- The rename was mentioned at the top and in Upgrade, while Upgrade claimed
  to be the only place. Only a one-line pointer remains at the top ("Not on
  crates.io yet. Install from a path dependency, see Upgrade."). The details
  live in Upgrade only.
- The "Open questions" section was deleted from the public docs. The public
  facts that remain are in "What it does not do": conformance not yet
  validated, mTLS and SAML2 not supported, with the reasons. Everything else
  that was unresolved moved to this file.

### Restored content

- "Which flow do I need?" table restored at the top of "What is OAuth2?",
  8 rows, each linking to its section.
- Configuration prose replaced with a 29-field table (key, env var, default,
  meaning), verified against `src/config.rs`. A leftover block of the old
  prose after "Rotate the signing key" (Client secrets, Default scopes,
  Refresh behavior, Device and PAR, Subjects, Token exchange, Registration
  and admin) was deleted as duplication. The table and the JWT client auth
  section already cover it.
- New "Reference" section with four tables, all verified: Routes (30 routes,
  from `src/provider.rs`), Token endpoint grants (6, from `src/http.rs`),
  Errors (from `PassportError::oauth_error()` in `src/passport.rs`), CLI
  commands (from `src/commands.rs`).
- "What it does not do" restored: no password grant, no implicit grant, no
  mTLS, no SAML2 bearer, no conformance claim. The account-suspension note
  now describes the `user_validator` hook instead of saying no check exists.
- Security points restored as callouts: revoke all tokens on password change
  (`revoke_all_for_user`), exact redirect URI matching (https only, http only
  on localhost, no fragment), no-store headers on token responses,
  constant-time comparisons, authorize page HTML-escaping, SQLite-vs-Postgres
  concurrency caveat.
- Token exchange rules expanded: scope subset (wildcards count, empty
  inherits the subject's), subject live and unrevoked and belonging to the
  calling client with a still-valid user, DPoP-bound subject needs a same-key
  proof (new token inherits the binding when no proof is given), only
  access-token types accepted, resource subset-checked and inherited, actor
  chain nested as `{"sub": actor_sub, "act": [previous]}` and stored on the
  new token's row, no actor token means `act` is None and the subject's
  previous chain is not carried over.
- DPoP proof construction explained (header `typ` exactly `dpop+jwt`, `alg`
  RS256/ES256 only and matching the key type, `jwk` required with no
  private-key members; claims `htm`, `htu`, `iat`, `jti` all required, `iat`
  window 300s past / 60s future, `jti` non-empty, at most 128 chars,
  single-use, TTL 360s; `ath` only checked on resource access, not at the
  token endpoint; `nonce` optional but must be server-issued if present;
  proof length cap 8192; errors 400 `invalid_dpop_proof` + `DPoP-Nonce` at
  the token endpoint, 401 + `WWW-Authenticate: DPoP` on resource access)
  plus a real RS256 Rust example mirroring `tests/package.rs:2904-2941`.
- Logout URIs: set via dynamic registration fields or the service method
  `set_client_logout_uris(id, frontchannel_logout_uri, backchannel_logout_uri,
  post_logout_redirect_uris)` (passport.rs:4249). Not via `update_client`,
  `update_client_options`, or `create_client`. Handler behavior described
  (revokes tokens, POSTs a signed logout token best-effort with a 5s timeout,
  redirects only on an exact match, renders a logged-out page with a hidden
  iframe per front-channel URI).
- Consent screen mock now matches the real view
  (`resources/views/authorize.html`): heading "Authorize {client_name}",
  scope checkboxes checked by default with the scope name in bold and the
  description after it, Authorize/Deny buttons. The docs state plainly it
  cannot be customized through any Passport API, and that `authorize_post`
  ignores the hidden form fields and reads from the session (only `decision`
  and the checked `scope[]` come from the POST).

### Technical errors fixed

- Signing key: `openssl genrsa 2048` replaced with
  `openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out
  private-key.pem`. The code only calls `RsaPrivateKey::from_pkcs8_pem`
  (`src/jwt.rs:89-102`), so a PKCS#1 PEM (`BEGIN RSA PRIVATE KEY`) fails.
  A literal `\n` in the env var does not work: the PEM string is copied
  verbatim with no conversion anywhere in the crate. The docs now use
  `export PASSPORT_JWT_PRIVATE_KEY_PEM="$(cat private-key.pem)"` (real
  newlines). Exception: `jwt_additional_public_keys_pem` accepts a JSON
  array, where serde_json decodes JSON `\n` escapes.
- Middleware: axum `.layer(middleware::from_fn(...))` replaced with the
  framework's `.middleware(...)` (testbed `src/routes/api.rs:37`).
  `require_passport_scope` takes an owned `String`, not `&str`
  (`src/middleware.rs:170-175`). `list_notes` now imports `Request`,
  `Response`, and `AccessToken`.
- Client API: `list_clients(Some(42))` corrected to `list_clients(42)` (it
  takes `i64`, passport.rs:1868). `find_client(1)` noted as returning
  `Option<Client>`. `ClientOptions` examples end with
  `..Default::default()` (it implements `Default`, 4 fields, all `Option`).
  `personal_access_token` and `client_credentials` return
  `Result<_, PassportError>`, not `laravel::Result`, so the snippets use
  `.map_err(|e| laravel::Error::msg(e.to_string()))?`. There is no
  `From<PassportError>` for `laravel::Error` anywhere in `src/`.
- "Managing clients" gained a "Create from code" subsection showing
  `create_client`, `create_public_client`, and
  `create_client_with_options` with their real signatures.
- CLI: `passport:client` has no `--public` flag. Public clients are made
  through dynamic registration with `token_endpoint_auth_method` set to
  `none`, or from code with `create_public_client`. `passport:token`
  requires `--user`, `--client`, and `--name`, and needs `--show-token` to
  display the token. `passport:audit` has no flags and prints the 20 most
  recent events; filtering is via `list_audit_events` from code.
- Dynamic registration: the docs show form fields, not a JSON body.
  `RegisterForm` is `#[laravel::input]` with all fields `Option<String>`;
  list fields are space- or comma-separated strings. The response has
  `client_id` as a STRING, `client_secret` present (null for public
  clients), `client_id_issued_at` and `client_secret_expires_at` as
  numbers (the latter always 0). Only `redirect_uris` is required.
- Row deletion claims: authorization codes are MARKED `revoked = true`, not
  deleted (purged later). Device codes are deleted on a successful poll.
  CIBA rows are deleted when the pair is issued. PAR rows are deleted when
  used. The docs now word each accordingly.
- Rate limiting: the old "per client, by IP address" is wrong. The throttle
  key is the client IP address (the framework keys by the authenticated user
  id when one is resolvable, but the machine routes have no session, so in
  practice the key is the IP). No client id is ever in the key. Different
  clients behind one IP share a bucket; one client from different IPs gets
  separate buckets. All 7 throttled routes share one counter. Over the limit
  the server answers 429 with a `Retry-After` header.
- Introspection example: `client_id` and `user_id` are NUMBERS, and there
  is no `username` field in the `Introspection` struct (passport.rs:385-415).
- PKCE: a per-client `pkce_required` column exists in the data model
  (`Client.pkce_required: Option<bool>`, models.rs:29-31). `Some(true)`
  forces PKCE on, `Some(false)` turns it off even under mode `all`, `None`
  follows the server mode. There is NO public service method to set it.
  The docs say to set the column directly.
- `dpop_jkt` at authorize time binds the issued code to that key. The old
  wording ("require DPoP for a client by setting its `dpop_jkt`") was
  corrected to this meaning.
- Secrets: `client_secret_jwt` is only advertised when
  `PASSPORT_SECRET_ENCRYPTION_KEY` is set. Without the key, new secrets are
  SHA-256 hashes and a standard client signing with the raw secret fails.
  The full caveat lives once in Security; the JWT client auth section links
  to it.

### Quality fixes

- `SPLIT_CODE` renamed to `AUTH_CODE` everywhere (7 placeholder occurrences)
  and explained once.
- Comma splices fixed across the doc, including lines that started with a
  stray `, the...` after the em-dash removal, the Testing section splice,
  and two more in "Protecting your API" and "Mobile app or SPA".
- Duplication removed: the Quickstart is the minimal path and the full
  walkthrough; "Web app with login" adds only what is new (prompt options,
  consent, logout) and links back for PKCE, the ID token check, and UserInfo.
  The leftover Configuration prose after "Rotate the signing key" was
  deleted (the table covers it). The JWT revocation caveat and the
  `client_secret_jwt` caveat are stated once in Security and linked from the
  JWT sections.
- Quickstart is now copy-pasteable end to end: generating `state` and
  `nonce`, the PKCE pair, saving all three in the session (labelled
  `session_set` stub), building and returning the redirect response, plus
  the callback. Every app-specific piece is a clearly labelled stub with a
  signature (`session_get` / `session_set`, `load_user`, CIBA
  `lookup_decision`). No undefined function is left without a STUB comment.
- Key rotation example added (add_signing_key, current_signing_kid,
  retire_signing_key) with the order of operations and when it is safe to
  retire the old key. Key rotation and password-change revocation added to
  the production checklist.
- Internal links: `#par--dpop` fixed to `#par-dpop` in 3 places. All 46
  internal links were checked against the 91 headings and resolve.

## What was verified and how

- The DPoP Rust example was compiled and run as written, extracted verbatim
  from the docs into a standalone crate in /tmp (never in the repo). Both proofs (token endpoint
  without `ath`, resource request with `ath`) sign, decode, and verify
  against a fresh RSA-2048 keypair, and the `ath` value matches
  base64url(SHA-256(token)). Deps used: jsonwebtoken 9, serde 1 (derive),
  base64 0.22, sha2 0.10, rand 0.8. The test harness used the `rsa` crate
  only to generate the keypair; the doc example itself does not need it.
- Method signatures, config keys, routes, CLI flags, error codes, and row
  lifecycle claims were checked by reading `src/passport.rs`,
  `src/http.rs`, `src/config.rs`, `src/provider.rs`, `src/middleware.rs`,
  `src/models.rs`, `src/commands.rs`, `src/jwt.rs`, `src/dpop.rs`,
  `src/lib.rs`, the 16 migration files, `resources/views/authorize.html`,
  and the testbed (`~/workspace/rupirate-testbed/src/routes/api.rs`,
  `src/app.rs`). Four verification subagents read the code independently
  and their findings were re-checked by hand before the docs were changed.
- Internal links were checked with a script (GitHub-style anchors): 46
  links, 91 headings, 0 missing.
- Final checks: 0 em-dashes, 0 `SPLIT_CODE`, 0 "Open questions", no internal
  jargon ("tier-2", test counts, "verified against the code",
  "if this file is stale"). Example values are consistent
  (https://auth.example.com, https://app.example, client 1, user 42).

## Could not verify

- Whether `request.parse::<RegisterForm>()` accepts an
  `application/json` body with string values. The framework's `parse` is
  outside this crate, and the crate's own integration test sends form
  fields. A JSON body with arrays cannot map onto the `Option<String>`
  fields. The docs show form fields. JSON support is unverified.
- Whether the UserInfo handler validates the bearer token internally. The
  provider attaches no middleware to the userinfo routes, and the handler's
  internal validation was not confirmed.
- The in-handler auth details of `register_get`, `register_update`, and
  `register_delete` beyond the Bearer registration-token requirement.
- Whether the framework supports overriding the `passport::authorize`
  view. The docs say there is no Passport API to customize the consent
  screen; the only documented route is turning Passport's routes off and
  writing your own authorize handlers.
- The exact throttle key in the framework's `Throttle` implementation. The
  provider uses plain `Throttle::per_minute(rate_limit)` with no `.by()`,
  `.bucket()`, or `.global()`, and the framework's default key is
  `|user:{id}` when an authenticated identity is resolvable, otherwise
  `|ip:{request.ip()}`. The docs say the key is the IP because the machine
  routes have no session. The framework's throttle code was not read line
  by line.
- Whether the Quickstart and other framework-dependent Rust snippets
  compile as written. They were verified by signature and route checks
  against the code, not by compiling. Only the DPoP snippet was compiled
  and run as written (see above).
- The `dpop_jkt` authorize-time binding storage was not fully traced beyond
  the field existing and being read at exchange.

## Decisions the user needs to make

- Admin client management: the admin API is read-only. Build
  create/revoke/disable client endpoints, or keep it read-only?
- Per-client PKCE: add a public `set_client_pkce` (or similar) service
  method, or leave the per-client opt-out as a direct column write?
- Consent screen customization: add an override hook or a view override,
  or keep the routes-off workaround as the only way?
- OIDC conformance: the suite has not been run. It needs a running OP, and
  the testbed does not compile (og-image error), so there is no server to
  point it at. Conformance is not claimed.
- mTLS and SAML2 remain blocked (the framework exposes no TLS peer
  certificate to handlers; no XML canonicalization/XMLDSig crate exists in
  the registry). These are documented as not supported, not faked.
