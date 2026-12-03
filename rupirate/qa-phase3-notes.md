# QA Phase 3 — Security — worker notes (started 2026-12-02 ~22:53 EST)

## Confirmed findings (evidence in this file; fixes below)

### F1 (High) Markdown stored XSS — rupirate-markdown
Probe: `cargo test -p rupirate-markdown --test probe` (throwaway test, since deleted).
Input `<script>alert(1)</script>`, `[click](javascript:alert(1))`, `<img src=x onerror=alert(1)>`,
`<iframe src=https://evil.example></iframe>` all pass through verbatim into `to_html` output.
pulldown-cmark 0.13.6 has no ENABLE_HTML flag (verified in registry source) — raw HTML is
always emitted. Any app rendering user-supplied markdown gets stored XSS.
Fix: filter parser events — drop Html/InlineHtml, neutralize javascript:/data:/vbscript:
link & image destinations (keep inner text).

### F2 (High) Schema.org `</script>` breakout — rupirate-schema-org
Probe: `script_tag(json!({"headline":"</script><script>alert(1)</script>"}))` emits the
payload verbatim inside `<script type="application/ld+json">` — closes the script element.
serde_json does not escape `/`. Fix: escape `</` as `<\/` (valid JSON escape) and `<!--`
as `<\!--` in the serialized JSON before wrapping.

### F3 (Medium) CSV formula injection — rupirate-excel + rupirate-simple-excel
Probe: `to_csv_string` writes `=2+5+cmd|' /C calc'!A0`, `@SUM(1+1)`, `+2+2`, `-2+2`,
tab/CR-prefixed `=2+2` verbatim. XLSX path is safe (write_string, not formula).
Fix: OWASP escaping — prefix cells starting (after leading spaces/tabs/CR) with `= + - @`
with a single quote `'`. Same in simple-excel write_csv.

### F4 (Medium) Honeypot HMAC timing oracle — rupirate-honeypot/src/honeypot.rs:140
`expected.as_slice() == given.as_slice()` — plain ==, early-exit. Fix: XOR-accumulate
constant-time compare (same pattern as url-signer lib.rs:193).

### F5 (High, package-level) Response-cache auth leak — rupirate-response-cache
Middleware caches ANY 200 GET under `method:full_url`, no auth/cookie awareness; serves
cached body (incl. personalized content/CSRF) to anyone. Testbed mitigates live by
scoping the middleware to public routes only (web.rs + app.rs comments) — guest
/dashboard -> 401 verified live, /blog X-Cache: HIT. But any app following the README
(`web.append(cache_response)`) leaks authed pages. Fix: skip requests with Authorization
or Cookie headers; never store responses with Set-Cookie or Cache-Control: private.

### F6 (Medium) Passport client-secret + PKCE plain timing — rupirate-passport
`hash_token(secret) != stored` (passport.rs authenticate_client) and `verifier == challenge`
(plain PKCE, exchange_code) use == on secrets. Fix: constant-time compare helper.
Also noted (not fixed in this pass): refresh-token reuse does NOT revoke the token family
(no family id is stored; reuse just errors, attacker's rotated pair stays live); auth-code
/ refresh rotation is check-then-update, not atomic (concurrent double-exchange race);
public clients may omit PKCE entirely (no enforcement). See report.

### F7 (High) Crawler SSRF — rupirate-crawler
No host/IP validation at all: start URL may be 127.0.0.1, 169.254.169.254, or any internal
host; reqwest follows redirects (up to 10) to any host; response.text() unbounded.
Fix: reject loopback/private/link-local/reserved IP literals + DNS-resolved private
addresses (default deny, opt-in flag), custom redirect policy applying the same check,
Content-Length pre-check + body cap.

### F8 (Medium, library-level) MediaLibrary path traversal — rupirate-medialibrary
`add_media` does `dir.join(file_name)` with caller-controlled file_name; `../` escapes
the per-media directory. LIVE testbed upload NOT exploitable: framework's
UploadedFile::client_name() basename-strips (verified: upload of `../phase3-probe.png`
as simon stored file_name `phase3-probe.png` under media/3/; probe row/files/job cleaned
up afterwards). Fix (defense in depth): basename-sanitize file_name in add_media/read.

### F9 (Medium, systemic) RwLock-poison unwrap DoS — ~60 sites (Phase 0 count)
`.read().unwrap()` / `.write().unwrap()` on RwLocks in request paths (permission,
settings, tags, schedule-monitor, tenancy, ...). A poisoned lock panics every later
request using that service until restart. Fix: mechanical replace with
`unwrap_or_else(|e| e.into_inner())` (poison recovery) across non-test src.

### F10 (Low/Medium) Tenancy storage traversal — rupirate-tenancy/src/storage.rs
`TenantStorage::path` formats `{prefix}/{tenant}/{path}` with no `..` sanitization;
a `../../` path escapes the tenant directory. Fix: strip ParentDir components.

### F11 (Medium) Webhook replay / no idempotency — rupirate-cashier
LIVE: same event id evt_test123 sent twice via mock-stripe-webhook.py -> both
`200 Received`, listener logged "invoice paid" twice. No dedup by event id anywhere
in cashier or the testbed listener. Signature + 300s tolerance verified good (constant
time, future timestamps rejected). Fix NOT attempted: dedup needs a durable event store;
needs a design decision (new table/trait). Reported as confirmed, unfixed.

### F12 (Medium) ODS decompression bomb — rupirate-spreadsheet-ods
`content.xml` read via unbounded `read_to_string` on the zip entry; quick-xml
RUSTSEC-2026-0194/0195 (quadratic/OOM) reachable on attacker ODS. Fix: capped read
(32 MiB) for content.xml. Excel/calamine RUSTSEC-2026-0436: no code-level fix available
(upstream); noted. Zip Slip NOT reachable: no .extract() anywhere; only by_name reads.

### Checked and found SOUND (with evidence)
- url-signer: constant-time XOR compare (lib.rs:193); verify rebuilds canonical URL from
  parsed pairs (param-order/dupe-expires tricks fail signature); expiry boundary inclusive.
- sanctum: SHA-256 hash at rest, subtle ct_eq verify, expiry enforced, prune works.
  No rate limiting on the guard (token is 40-char alphanumeric; online guessing infeasible) — Info.
- passport: redirect_uri exact match (models.rs:29-31); auth codes single-use (revoked
  before checks); refresh rotates; scope allow-list enforced; tokens hashed at rest.
- query-builder: in-memory, allow-listed filters/sorts/includes only; page size clamped
  to max_page_size; no SQL involved (no injection surface in the package itself).
- permission: exact-match checks, no wildcards; cache invalidated on all service writes.
- cashier amounts: i64 minor units everywhere (models.rs); only display uses f64.
- socialite: live /auth/facebook redirect carries random state + PKCE S256 (framework).
- feed: all fields escaped in RSS/Atom/JSON.
- backup: zip entry names are relative (strip_prefix); destination skipped from sources.
  Backup archive file itself uses default umask perms (0600 fix planned, F13).
- health EnvironmentCheck reports only set/not-set, never the value.
- markdown/sitemap/site-search ignored doctests: not re-tested (Phase 0 covered).

### NOT TESTED
- browsershot / pdf / lighthouse live rendering: no Chrome (Phase 1 exhausted all avenues).
  URL/arg handling reviewed statically: Command::new with args (no shell); URL passed as
  final positional arg — a URL starting with `--` would be parsed as a Chrome flag
  (argument injection, Low; caller-controlled URL only). pdf.rs tokio Command args[0]
  similar. No fix attempted.
- ssl-certificate live fetch: external TLS blocked by proxy (Phase 1).
- Stripe API calls: StripeClient hardcodes api.stripe.com, no base-URL override (Phase 1).
- cargo-fuzz: needs nightly; only stable toolchain installed here — NOT TESTED (reason:
  cargo-fuzz requires nightly; proptest on stable used instead, see fuzz section).
- Algolia/Typesense scout engines: no local servers/accounts (Phase 1).

## Fix log (test-first commits; hashes filled in as made)
- (pending)
