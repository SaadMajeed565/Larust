# Rupirate Testbed — Phase 1 QA

A REAL running Laravel Rust 0.1.4 application that wires in **all 55 rupirate packages**
(54 packages + `rupirate-inspire`) the way a new user would, so later QA phases can attack
it through real HTTP requests, CLI commands, and queued jobs.

- App dir: `~/workspace/rupirate-testbed/` (this directory)
- Packages: `~/workspace/rupirate/` (Cargo workspace, path dependencies)
- Framework: `laravel-rust` 0.1.4 (single release binary when deployed)
- Default database: **SQLite** (`database/database.sqlite`, `DATABASE_URL=sqlite:database/database.sqlite?mode=rwc`)
- App port: **8000** (`http://127.0.0.1:8000`)

## Start it

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cd ~/workspace/rupirate-testbed

# 1. Services (Meilisearch + 4 local mock servers; fake credentials only)
./services/start-services.sh start
./services/start-services.sh status   # check all are UP

# 2. Migrate (app migrations + all package migrations)
./target/release/rupirate-testbed migrate
# (or: cargo run -- migrate — the dev binary; there is no ./app binary)

# 3. Seed messy data (100 users, 100k posts, 10k comments, 500 invoices,
#    50 subscriptions, 20 products, corrupt/empty/huge fixture files)
./target/release/rupirate-testbed testbed:seed
# (--posts N to change the post count; default 100_000)

# 4. Run the app — DETACHED (never a bare foreground server in a terminal):
setsid nohup env TMPDIR=$PWD/.tmpdir ./target/release/rupirate-testbed >> /tmp/testbed-server-release.log 2>&1 < /dev/null &
# (dev binary: ./target/debug/rupirate-testbed, log /tmp/testbed-server.log)
# Smoke-test runs only: timeout 30 ./target/release/rupirate-testbed ...
# The binary serves on 127.0.0.1:8000; /up returns 200 when healthy.
```

Notes:
- `/tmp` is a 512 MB tmpfs: run cargo with `TMPDIR=$PWD/.tmpdir cargo ...`.
- Every shell command needs `export PATH="$HOME/.cargo/bin:$PATH"` first (cargo lives in `~/.cargo/bin`).
- MiniJinja views under `resources/views/` are read at runtime — ship them alongside the binary.
- `cargo check` passes clean (2026-12-03). Only warning is a deprecation inside `rupirate-honeypot` itself.
- **Release build: `cargo build --release` finished 2026-12-03 03:38 UTC in 111m 59s.**
  Single binary `target/release/rupirate-testbed`, 143,795,280 bytes (~137 MB).
  No `[profile.release]` section in `Cargo.toml` — the slowness is dependency-graph size
  (printpdf/azul/dompdf chain is the slowest part) + VM contention, not LTO.
- **Server restarts 2026-12-03 (PID 20489 → 20681 → 21742 → 37628) were deliberate**,
  not crashes: 20489 killed to pick up the `MAILCOACH_URL` fix; 20681 killed to switch to
  detached `setsid nohup` running per user instruction; 21742 (dev) stopped when the
  release binary took over on port 8000 (PID 37628, own session, log
  `/tmp/testbed-server-release.log`).

## Services

| Service | Address | Status |
| --- | --- | --- |
| App (release binary) | 127.0.0.1:8000 | runs after `cargo build --release` |
| Meilisearch 1.18.0 | 127.0.0.1:7700 | UP (`{"status":"available"}`) — binary from GitHub releases |
| Mock OAuth provider | 127.0.0.1:18080 | UP — fake authorize/token/userinfo, user `mock@testbed.local` |
| Mock Mailcoach | 127.0.0.1:18081 | UP — fake transactional send, lists, subscribers, campaigns |
| Mock GA4 | 127.0.0.1:18082 | UP — fake `runReport` (daily + pagePath rows) |
| Mock Ray (HTTP) | 127.0.0.1:23517 | UP — captures to `services/ray-captured.jsonl` (Ray posts HTTP, not UDP) |
| PostgreSQL 16.15 | 127.0.0.1:5432 | UP (installed via apt 2026-12-03 03:42 UTC; cluster started with `pg_ctlcluster 16 main start`). DB `testbed_pg`, user `testbed` / fake password `testbed`, table `notes` (3 rows incl. emoji + RTL + long string). **Dump verified live:** `GET /tools/dump-pg` → 200, 2779 bytes, byte-identical to a direct `pg_dump`. NOTE: an earlier session's claim that Postgres/MySQL were already running (02:37 UTC) was wrong — no trace of them existed on the system (no packages, no data dirs, no apt history); the install had never completed. Installed fresh in this session. |
| MySQL 8.0.46 | 127.0.0.1:3306 | UP (installed via apt 2026-12-03 03:42 UTC; started with `service mysql start`). DB `testbed_mysql`, user `testbed` / fake password `testbed`, table `notes` (2 rows incl. emoji + RTL). **Dump verified live:** `GET /tools/dump-mysql` → 200, 2005 bytes. Direct `mysqldump` prints a tablespace warning (needs PROCESS privilege) but still exits 0 and dumps the rows. |
| SQLite | `database/database.sqlite` | Default app DB |

All mock servers are small Python scripts under `services/` with FAKE credentials only.
No real Stripe, no real OAuth providers, no money spent, nothing published.

### NOT TESTED — services

- **Headless Chrome: NOT TESTED.** `chromium-browser` from apt is only a snap stub
  ("requires the chromium snap"); `snap install chromium` fails twice (snapd not running,
  then squashfs mount failure — the VM cannot mount squashfs). Chrome .deb from
  dl.google.com is blocked (proxy 403), chrome-for-testing from storage.googleapis.com is
  403, Playwright CDN unreachable, deb.debian.org 403, ungoogled-chromium GitHub releases
  report 0 assets via the API. Stretch fallback in progress: install `docker.io` via apt,
  pull a Chrome image from Docker Hub (allowed), extract the chrome binary with
  `docker cp` — only helps if the extracted binary runs standalone. Until then
  `rupirate-browsershot`, `rupirate-pdf` live rendering, and `rupirate-lighthouse` are
  NOT TESTED live (their handlers exist and return a graceful error).
- **Algolia / Typesense (scout engines): NOT TESTED.** Algolia is SaaS (no account, no
  real credentials); Typesense has no local server installed. Scout is exercised against
  local Meilisearch and the `collection` driver.
- **Stripe API calls: NOT TESTED.** `StripeClient` hardcodes `https://api.stripe.com/v1`;
  there is no base-URL override, and real Stripe is forbidden. Only the webhook path is
  exercised (local HMAC-signed POSTs, see below).

## Routes / commands / jobs per package

### HTTP routes registered by providers

| Package | Route | Notes |
| --- | --- | --- |
| cashier | `POST /stripe/webhook` | HMAC-SHA256 `Stripe-Signature` verified against test secret `whsec_testbed123`; dispatches typed `WebhookReceived` events. Bad signature / stale timestamp → 400; missing secret → 500. Send with `services/mock-stripe-webhook.py`. |
| feed | `GET /feed/{name}` | `?format=atom\|json` (RSS default). Blog feed registered in `booted`. |
| health | `GET /health` | JSON, 200/503. Built-ins: DB + writable-dir checks; custom `PostsExistCheck` registered in `booted`. |
| inspire | `GET /inspire` | Random quote. |
| passport | `/oauth/authorize`, `/oauth/token`, `/oauth/revoke`, `/oauth/introspect` | Prefix via `PASSPORT_PREFIX` (default `/oauth`). |
| schedule-monitor | `GET /schedule-monitor` | JSON list of monitor issues. |
| site-search | `GET /search?q=…` | In-memory inverted index over seeded posts. |
| sitemap | `GET /sitemap.xml` | Generated by `sitemap:generate`. |
| socialite | `GET /auth/{provider}`, `GET /auth/{provider}/callback` | JSON profile flow. Facebook driver registered with FAKE creds; `/auth/facebook` redirects to real Facebook authorize URL (do not complete it — no real account). |

### App routes that exercise packages

| Route | Package(s) exercised |
| --- | --- |
| `GET /blog`, `GET /blog/{post:slug}` | markdown (body → HTML), schema-org (JSON-LD), translatable (fr/de titles) |
| `GET /api/posts`, `GET /api/posts/{post}`, `POST /api/posts`, `PUT /api/posts/{post}` | query-builder (filter/sort/paginate), activitylog (create/update diffs), tags (attach/sync), site-search (index on create) |
| `POST /login`, `POST /register` | suspicious-login (`check_and_record` in the login handler) |
| `GET /dashboard`, `GET /admin/analytics`, `GET /admin/settings` | settings (read/write), analytics (mock GA4), schedule-monitor issues, activitylog feed |
| `GET /api/me` (Sanctum token) | sanctum (`create_token`, `CheckAbilities`) |
| `GET /api/passport-me` (Passport token) | passport (client + token flow, scope middleware) |
| `GET /api/search?q=…` | scout (Meilisearch) |
| `POST /api/data-demo` | data (`DataService::decode` + validation, 422 on invalid) |
| `GET /api/translated-posts`, `GET /api/settings/{key}` | translatable, settings |
| `GET /billing/invoices`, `GET /billing/invoices/{id}/pdf` | dompdf (`load_view` → PDF), period (subscription dates) |
| `POST /billing/checkout` | cashier (graceful not-configured path — no Stripe secret set) |
| `GET /uploads`, `GET /uploads/new`, `POST /uploads` | image (Intervention thumbnail), spatie-image (fit + grayscale), image-optimizer (binary chain), medialibrary (store + conversions) |
| `GET /exports/users.xlsx`, `.csv`, `.ods`, `simple.csv` | excel (XLSX/CSV), spreadsheet-ods (round-trip), simple-excel (CSV round-trip) |
| `GET /exports/pdf-text` | dompdf → pdf-to-text round-trip |
| `GET /tools`, `GET /tools/dump`, `GET /tools/dump-pg`, `GET /tools/dump-mysql` | calendar-links, holidays, opening-hours, url-signer, og-image (SVG), temporary-directory, ray; db-dumper (SQLite dump to string; Postgres + MySQL dumps via `pg_dump`/`mysqldump`) |
| `GET /tools/ssl` | ssl-certificate (live check of example.com) |
| `GET /tools/screenshot`, `/tools/pdf`, `/tools/lighthouse` | browsershot, pdf, lighthouse — graceful error while Chrome is unavailable |
| `GET /contact`, `POST /contact` | honeypot (field + time-token validation, 422 on bots) |
| `GET /tenant` (+ `X-Tenant` header) | tenancy (header identification, tenant-scoped run) |
| `GET /robots.txt` | robots-txt builder |
| `GET /login/{provider}/redirect`, `GET /login/{provider}/callback` | framework social login + app `MockDriver` (local mock OAuth server) — full login flow with fake credentials |
| `GET /old-blog` → 301 `/blog` | missing-page-redirector (env JSON rule + runtime rule) |

### CLI commands (all 44 package commands + app commands)

```
activitylog:clean            backup:run / backup:clean / backup:list
cashier:info                 health:check
inspire:list                 mailcoach-mailer:send-test <email>
media:regenerate / media:clear
og-image:generate "Title" [--svg] [--output og.png]
package:make <name> [--config --commands --views --migrations]
passport:client / passport:token / passport:purge
pdf:make <url|html> --html [--output ...]   (needs Chrome — NOT TESTED live)
permission:create-role / permission:create-permission / permission:cache-reset
response-cache:clear / response-cache:forget <url>
sanctum:prune-expired
schedule-monitor:list / schedule-monitor:check
scout:flush / scout:status
scramble:export [--output openapi.json] [--ui]
settings:list / settings:get / settings:set / settings:forget
site-search:stats / site-search:clear / site-search:save / site-search:load
sitemap:generate [--output ...] [--crawl]
suspicious-login:list / suspicious-login:forget <user>
tags:list / tags:create / tags:delete
tenants:create <id> <domain> / tenants:delete / tenants:migrate / tenants:list
translatable:locales
testbed:seed [--posts N]     (app seed command; default 100_000 posts)
```

### Queued jobs and workflows

| Job / workflow | Packages exercised |
| --- | --- |
| `ProcessUpload` | medialibrary (store + conversions) |
| `SendDigest` | markdown (digest body → HTML), mail |
| `ExportUsers` | excel (XLSX export), temporary-directory |
| `CrawlSite` | crawler (same-host crawl, blocking via `spawn_blocking`) |
| `ImportSpreadsheet` | excel chunk import |
| `OnboardUser` workflow | mail (welcome now, tips after 3-day sleep if no posts) |

### Scheduled tasks (`src/console/mod.rs`)

`backup:run` daily, `health:check` every 5 min, `activitylog:clean` weekly,
`sanctum:prune-expired` daily, `schedule-monitor:check` every 5 min, `inspire` hourly.

## Seed data (messy, by design)

`testbed:seed` creates: 100 users (2 demo logins: `admin@testbed.local` / `password`,
`simon@testbed.local` / `password`), 10 teams + 50 pivots, 100,000 posts (emoji/unicode,
Arabic RTL, 240-char titles, empty strings, null excerpts, fr/de translations every 7th),
10,000 comments, 500 invoices, 50 subscriptions, 20 products. A duplicate-slug insert is
attempted and must be rejected (logged). Fixture files under `storage/app/fixtures/`:
`corrupt.xlsx`, `corrupt.ods`, `corrupt.pdf`, `corrupt.png`, `empty.csv`, `huge.csv`
(200k rows).

## Exercise results

`./exercise.sh` with the app running and services up; results in `exercise-results.log`.

- **2026-12-03 ~02:40 UTC, dev binary: 55 passed, 1 failed.** Only failure: `GET /tools/dump`
  → 503 (framework 30s request timeout; the 134 MB SQLite dump took 28–36s in debug).
- **2026-12-03 ~03:40 UTC, release binary (PID 37628): 56 passed, 0 failed.**
  `GET /tools/dump` → 200 in 8.98s. The debug-only timeout is a build-mode artifact, not a
  package defect.
- **2026-12-03 ~03:53 UTC, rebuilt release binary (PID 48788, with the two new dump
  routes): 58 passed, 0 failed.** `GET /tools/dump-pg` and `GET /tools/dump-mysql` both
  200. This is the final exercise result on the shipped binary.
- Earlier runs: 35 passed / 15 failed (~01:57, Meilisearch down + login 419 CSRF + cascading
  401s), 46 passed / 4 failed (~02:06), 50 passed / 1 failed (~02:08).

### Manual flows verified live (not in exercise.sh)

- **Sanctum:** login (302) → fresh CSRF token from authed page (token rotates on login) →
  `POST /tokens` → `1|…` → `GET /api/me` with Bearer → 200
  `{"id":101,"name":"Admin","email":"admin@testbed.local"}`; without token → 401.
- **Passport:** `passport:client --name "Testbed App"` → client 1 (secret is test-only).
  Password grant → `unsupported_grant_type`. Client-credentials with `scope=read` works after
  `PASSPORT_SCOPES=read,write` in `.env` (default empty = tokens carry no scopes).
  Authorization-code flow end-to-end via consent form (`decision=allow`; without it →
  `access_denied`): code → access + refresh token; code reuse → `invalid_grant`. Refresh
  grant rotates the refresh token. Revoke → 200, then `/api/passport-me` → 401.
  Introspection with client auth → `{"active":true,…}`; without → `invalid_client`.
- **Tenancy:** `tenants:create acme acme.testbed.local --database=sqlite:///tmp/acme-test.db`
  stored an unusable URL (no `?mode=rwc` → SQLite error 14 at first use; the command does
  not validate). Re-created with `?mode=rwc`, `tenants:migrate --tenant=acme` created the
  file (401 KB), `GET /tenant` with `X-Tenant: acme` → 200. `tenants:delete` needs `--force`
  non-interactively.
- **Stripe webhook:** valid `invoice.paid` and `customer.subscription.deleted` → 200
  "Received", listeners logged typed events; tampered body → 400; wrong secret → 400.
- **Mock OAuth login:** `/login/mock/redirect` → mock authorize (code `mock-code-123`) →
  callback → user 103 created (`Mock User`, `mock@testbed.local`, provider `mock`) →
  `/dashboard` 200, session live.
- **Jobs:** `testbed:dispatch-demo` + `queue:work --stop-when-empty` ran all 4: SendDigest
  (mailed via log mailer), ExportUsers (`users.xlsx`, 6821 bytes), CrawlSite (21 pages,
  43.6s; SQLite "database is locked" warnings on reservation renewal, job still completed),
  ImportSpreadsheet (102 rows). jobs table 0 remaining, failed_jobs 0.
- **Workflow:** register new user (Worf, id 104) → OnboardUser run created; `queue:work`
  advanced it: "send welcome email" step completed, run now `waiting`, wakes 2026-12-06
  02:25:45 UTC (3-day sleep). `workflow:list` / `workflow:show` work.
- **Upload:** `POST /uploads` (4×4 red PNG) → media_id 1, thumb 5005 bytes, optimizer saved
  343 bytes; ProcessUpload job → media_id 2.
- **Scout:** `testbed:index-posts --limit 1000` indexed 1000 docs into Meilisearch (stats
  confirm); `/api/search?q=quick brown fox` returns keys. Indexing is async — search
  immediately after indexing returns `[]`; retry after seconds works. `search:index` only
  creates the index + settings, does NOT index documents.
- **Site-search:** in-memory index is per-process, so the server seeds it at boot (first 1000
  published posts; best-effort, warns if the table doesn't exist yet). `/search?q=…` returns
  scored results.
- **Mailcoach SDK:** `GET /admin/mailcoach` returns lists from the mock. `MAILCOACH_URL`
  must include the `/api` suffix (`http://127.0.0.1:18081/api`) — without it the SDK hits
  `/email-lists` → 404.
- **Postgres/MySQL dumps verified live (2026-12-03 ~03:44 UTC, debug binary port 8001,
  then re-verified in the final release exercise):** `GET /tools/dump-pg` → 200, 2779 bytes,
  byte-identical to a direct `pg_dump`; `GET /tools/dump-mysql` → 200, 2005 bytes.
  Setup required `GRANT ALL ON ALL TABLES` **and** `GRANT ALL ON ALL SEQUENCES` for the
  `testbed` Postgres user (tables created by the `postgres` superuser otherwise fail
  `pg_dump` with "permission denied").
- **CLI spot-checks:** `health:check` (all 3 checks pass incl. custom posts check),
  `cashier:info`, `settings set/get/list`, `tags create/list`, `tenants list`,
  `schedule-monitor list/check` (healthy, exit 0), `scout:status`, `site-search:stats`,
  `translatable:locales`, `backup:list/run` (zip 7 MB, 9 files, includes the 134 MB
  `database.sqlite`), `sitemap:generate` (0 URLs; `--crawl` found 1 — the homepage),
  `scramble:export` (62 routes, OpenAPI 3.1.0, valid JSON), `og-image:generate` (287-byte
  SVG), `mailcoach-mailer:send-test`, `suspicious-login:list`, `sanctum:prune-expired` (0),
  permission commands, `response-cache:clear`, `list` (44 package commands + 3 testbed
  commands + framework commands).

## README discrepancies (found while wiring — the key deliverable)

Packages were wired ONLY by following each README. Every place a README was wrong,
incomplete, or needed more than two steps is listed here.

### Per-package wiring table

| Package | README accurate? | Steps needed | Notes |
| --- | --- | --- | --- |
| activitylog | Yes | 2 | Provider + migration; fluent logger API as documented. |
| analytics | Partial | 3 | Bearer-token auth only, no service-account JWT grant (noted in README). `ANALYTICS_BASE_URL` override is what makes local testing possible — the README documents it, but only in the config table. |
| backup | Yes | 2 | SQLite file copy works; pg_dump/mysqldump now exercised via the db-dumper routes (see Services). |
| browsershot | No — usage missing | 3+ | README has no usage example (see agnostic-README note). Needs Chrome (NOT TESTED live). |
| calendar-links | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| cashier | Partial | 2 | **No base-URL override**: `StripeClient` hardcodes `https://api.stripe.com/v1`, so Stripe API calls cannot be pointed at a mock server. Webhook path is testable; API calls are NOT TESTED. |
| crawler | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| data | Partial | 2 | **`Data` has no derive macro** — the trait must be implemented manually (`rules()`, `from_json`, `validate()`). The README shows the manual impl; a new user expecting `#[derive(Data)]` will be surprised. **Framework trap:** the framework runs `ConvertEmptyStringsToNull` on web/API routes, so `{"title":""}` decodes as null and `DataService::decode` fails with `DataError::Json` — the handler must map it to 422 itself. |
| db-dumper | No — usage missing | 3+ | README has no usage example. `dump_to_string` is on the `Dumper` trait, not the struct — must `use rupirate_db_dumper::Dumper`. SQLite dump verified live (release: 200 in 8.98s for a 134 MB DB; debug: 28–36s and trips the framework's 30s request timeout → 503). Postgres/MySQL dumpers shell out to `pg_dump`/`mysqldump` (passwords via `PGPASSWORD`/`MYSQL_PWD` env, never on the command line) — both verified live via `/tools/dump-pg` (200, 2779 bytes, byte-identical to direct `pg_dump`) and `/tools/dump-mysql` (200, 2005 bytes). **Setup lesson:** `pg_dump` needs more than DB ownership — the dump user needs `GRANT ALL ON ALL TABLES` **and** `GRANT ALL ON ALL SEQUENCES` (tables created by another role fail with "permission denied for table/sequence" otherwise). MySQL `mysqldump` prints a tablespace warning without PROCESS privilege but still exits 0. |
| dompdf | Yes | 2 | Images NOT supported yet (README says so). `load_view` works. |
| excel | Partial | 2 | **`Cell::Number` takes `f64`, not `i64`** — README examples use integers in prose; the type is `f64`. `import_xlsx_in_chunks(bytes, chunk_size: Option<usize>, on_chunk)` — `chunk_size` is `Option<usize>` and it returns the row count (`usize`). |
| feed | Partial | 3 | **`FeedRegistry::register` takes a SYNC builder** — it cannot query the DB, so the testbed registers static demo items. A new user who wants a feed from their models must cache the data elsewhere first. README does not call this out. **Unknown `?format=` silently serves RSS** (post-QA decision, 2026-12-03): `FeedFormat::from_name` falls back to the configured default format for an unrecognised value instead of 400ing — documented here rather than changed, since the fallback is by design in the package. |
| health | Yes | 2 | Custom checks implement `Check` with an async `run`; as documented. |
| holidays | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| honeypot | Yes | 2 | Middleware + `render()` as documented. |
| image | Yes | 2 | `ImageManager` must be injected, not constructed — as documented. |
| image-optimizer | Partial | 2 | Shells out to external binaries (`jpegoptim`, `optipng`, `pngquant`, `gifsicle`, `cwebp`/`svgo`); none were installed on the VM — installed via apt during this phase. README lists the binaries but a new user gets runtime failures, not a build error, if they are missing. |
| inspire | Yes | 1 | Provider only. |
| lighthouse | No — usage missing | 3+ | README has no usage example. Needs Chrome (NOT TESTED live). |
| mailcoach-mailer | Yes | 2 | `MAILCOACH_API_BASE_URL` override makes local mock testing possible. |
| mailcoach-sdk | Yes | 2 | `MAILCOACH_URL` + token; list endpoints return `Paginated<T>`. **`MAILCOACH_URL` must include the `/api` suffix** (`http://127.0.0.1:18081/api`) — the README example shows it, but without it the SDK hits `/email-lists` → 404. |
| markdown | Yes | 1 | Free function `to_html` + `Markdown` service. |
| medialibrary | Yes | 2 | `media_for(model_type, model_id, collection)` takes THREE args (README is explicit). Conversions `thumb`/`preview` built in. |
| missing-page-redirector | Yes | 2 | Middleware must be added by the app; env JSON rules as documented. |
| og-image | Yes | 2 | `.to_svg()` needs no font; `.render_png()` needs a TrueType font. |
| opening-hours | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| package-tools | Yes | 2 | `Package::new(…).scaffold(path)?` as documented. `package:make test-pkg --config --commands --views --migrations` verified via CLI: scaffolded `src/config.rs`, `src/commands.rs`, `resources/views/index.html`, `build.rs`, a migration, `tests/package.rs`, README + CHANGELOG (scaffold removed after verification). Note: names must be lowercase-hyphenated (`TestPkg` → "invalid package name"). |
| passport | Partial | 3 | Middleware names (`authenticate_with_passport`, `require_passport_scope`) and token-from-extension pattern are documented; the documented gap (authorize screen reads the session user without re-validating the session fingerprint) is real and noted in the README. **Password grant is unsupported** (`unsupported_grant_type`); scopes are allow-listed via `PASSPORT_SCOPES` (empty default = tokens carry no scopes, so requesting `read` fails with `invalid_scope` until the env is set). Auth codes are single-use; refresh tokens rotate; introspection requires client auth. The original testbed handler used `Authenticated<User>`, which fails under passport middleware ("this route has no request guard") — the working handler reads `request.extension::<AccessToken>()`. |
| pdf | No — usage missing | 3+ | README has no usage example. Needs Chrome (NOT TESTED live). `pdf:make --html "<h1>hi</h1>"` verified via CLI: fails gracefully with `headless browser not found at "chromium"; install Chromium/Chrome or set PDF_CHROME_PATH`, no file written. |
| pdf-to-text | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| period | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| permission | Yes | 2 | Raw `db::query!` on the five tables; cached per model, cleared on writes. |
| query-builder | Yes | 2 | `QueryBuilderService::from_request(&request)` as documented. |
| ray | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. **Sends HTTP POST to `http://localhost:23517`, not UDP** (mock rewritten as an HTTP server; capture verified in `services/ray-captured.jsonl`). **`ray().send()` panics in async handlers** — it builds a `reqwest::blocking::Client` and dropping it inside an async context panics ("Cannot drop a runtime in a context where blocking is not allowed"); must run on a blocking thread (`spawn_blocking`). README has no usage example and no warning. |
| response-cache | Partial | 3 | **The provider does NOT register middleware itself** — the app must add `rupirate_response_cache::cache_response` in `with_middleware`. The README documents this, but a new user who only adds the provider gets no caching and no error. **SECURITY: the cache key is `prefix:method:full_url` only — no auth/cookie component, and the config has no exclusion/auth-awareness.** Following the README (append to the whole web group) caches the authed dashboard and serves it to guests (verified: guest `/dashboard` → 200, cache-bust → 401), and caches forms with stale CSRF tokens. The only guard is `Cache-Control: no-store/no-cache` on the response. Testbed fix: `cache_response` applied ONLY to the public cacheable route group in `src/routes/web.rs`; forms + signed-in area are outside it. **Post-QA (2026-12-03): the dump routes (`/tools/dump`, `/tools/dump-pg`, `/tools/dump-mysql`) were moved OUT of the cached group** — they served stale cached 200s through the Postgres outage (L6). |
| robots-txt | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| sanctum | Partial | 3 | **The guard is per user type and the app must register it as a service** (`services.singleton(...)` returning `SanctumGuard::<User>`) — the provider only registers the `Sanctum` singleton, the command, and the migration. README documents this, but it is a third step a new user can miss. |
| schedule-monitor | Yes | 2 | Route + commands as documented. |
| schema-org | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| scout | Yes | 2 | `SCOUT_DRIVER` / `MEILISEARCH_HOST` env as documented; `Searchable` trait for models. **Indexing is async** — search immediately after `testbed:index-posts` returns `[]`; retry after seconds. **`search:index` only creates the index + settings; it does NOT index documents.** |
| scramble | Partial | 2 | **Deliberately no live HTTP route** — the framework exposes the route table to `route:list` but not to request handlers, so docs are export-only (`scramble:export` → `openapi.json`, `--ui` for Scalar `docs.html`). README states this. |
| settings | Yes | 2 | Dotted keys, JSON values, commands as documented. Needs the `settings` table migrated. **Framework trap:** a bare `String` handler param binds the request BODY (empty on GET → empty key → 500); route params need `Params<T>`. |
| simple-excel | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. **`write_csv` fails if `temp_dir()` doesn't exist** (TMPDIR pointed at a fresh `.tmpdir`); the handler creates the dir first. |
| site-search | Yes | 2 | In-memory index; `save_to_file`/`load_from_file` for persistence. **The index is per-process** — a fresh CLI process sees 0 docs, and the web server must seed it at boot (testbed seeds the first 1000 published posts in `app.rs` `booted`). |
| sitemap | Yes | 2 | `Sitemap::new(base).add_url(…)` + `sitemap:generate`; crawler same-host only. **The service starts empty (0 URLs)**; `--crawl` populates from the live site (1 URL — the homepage only). |
| socialite | Partial | 3 | Facebook driver as documented; the callback returns the profile as JSON and does NOT log the user in (README states this). The framework login flow (`/login/{provider}/…`) is separate from the package routes (`/auth/{provider}/…`) — the two can collide on callback paths if both are enabled with the same redirect URI; the testbed uses different callback paths for each. |
| spatie-image | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| spreadsheet-ods | No — usage missing | 3+ | README has no usage example. Crate name `rupirate-spreadsheet-ods` maps to module `rupirate_spreadsheet_ods` (not `rupirate_ods`). |
| ssl-certificate | No — usage missing | 3+ | README has no usage example. `for_host`/`for_host_port` live on the unit struct `SslCertificate`, NOT on `Certificate`. |
| suspicious-login | Partial | 3 | **Default store is in-memory**; **there is no framework login event in laravel-rust 0.1.4**, so the app must call `check_and_record(user_id, &LoginContext::from_request(&request))` manually from its login handler. README documents both, but a new user wiring only the provider gets no detection. |
| tags | Partial | 3 | **Default store is in-memory**; DB persistence needs `TagService::with_store(Arc::new(DbTagStore::new()), &config)` — the testbed overrides the provider's store in `app.rs` so web data and `tags:*` commands agree. **`HasTags` must be implemented manually** for each model (`taggable_type`, `taggable_id`). README documents both. |
| temporary-directory | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |
| tenancy | Yes | 3 | `tenants:create` + `IdentifyTenant` middleware + `run_as`; SQLite tenant files need `?mode=rwc`. Provider `boot` pre-registers tenant connections best-effort (warns, never fails boot). **`tenants:create` does not validate the database URL** — it stored `sqlite:///tmp/acme-test.db` without `?mode=rwc`, which fails with SQLite error 14 at first use. `tenants:delete` needs `--force` non-interactively. |
| translatable | Yes | 2 | `Translations`/`TranslatableFields` are `db::Json` model field types; `HasTranslations` trait must be in scope to call `get_translation`/`set_translation`. |
| url-signer | No — usage missing | 3+ | README has no usage example. API from `src/lib.rs`. |

### Cross-cutting README gap: the 19 framework-agnostic libraries

These packages have **no `ServiceProvider`** and their READMEs contain **no usage examples at
all** — only the line "See the crate documentation (`cargo doc --open -p <crate>`) and the
integration tests under `tests/`":

`browsershot`, `calendar-links`, `crawler`, `db-dumper`, `holidays`, `image-optimizer`,
`lighthouse`, `opening-hours`, `pdf-to-text`, `period`, `ray`, `robots-txt`, `schema-org`,
`simple-excel`, `spatie-image`, `spreadsheet-ods`, `ssl-certificate`, `temporary-directory`,
`url-signer`.

A new user cannot wire any of these from the README alone; their APIs had to be extracted
from `src/lib.rs` `pub fn` signatures and the integration tests. This is the single biggest
documentation gap in the ecosystem.

### Post-QA testbed fixes (Worker C, 2026-12-03)

All findings below are from `../rupirate/QA-REPORT.md` §2; regression tests
live in `tests/testbed_fixes.rs` (M15, M16, M19, M20, L9), package tests in
`rupirate-backup` (M12) and `rupirate-tenancy` (L9).

- **M10 — access log recorded full URL paths incl. secrets.** The
  framework kernel logs every request's path (`laravel::request` span +
  summary line) and the app cannot redact it — there is no app logging
  middleware hook. Fix: `.env` sets `LOG_LEVEL=info,laravel::request=off`,
  which stops logging request paths entirely (trade-off: in-request log
  lines lose their request context and there is no per-request summary
  line). Redacting path segments instead needs a framework change.
- **M12 — backups contained live session IDs.** `rupirate-backup` now
  deletes the rows of `BACKUP_EXCLUDE_TABLES` (default `sessions`) from a
  temporary copy of the SQLite file (via the `sqlite3` CLI, as db-dumper
  already does) and `VACUUM`s it before zipping; the live database is
  never modified. `.env` sets `BACKUP_EXCLUDE_TABLES=sessions`.
- **M13 — `APP_DEBUG=true` 500 pages rendered app source** (incl. the
  `misc.rs` `.password("testbed")` call). `.env` now sets
  `APP_DEBUG=false`; the 500 page is the generic error view. The
  hardcoded password is a fake test credential, unchanged.
- **M15 — slow endpoints.** `GET /api/posts` loaded all 66,667 published
  rows before collection pagination (p50 13.3s). `src/http/handlers/posts.rs`
  now filters/sorts/paginates at the DB; same `Page` response shape.
- **M16 — concurrent writes not transactional.** Post creation now runs
  inside `db::transaction_with_attempts(3, …)` (post + tags + activity
  log); search/Scout indexing runs only after the commit.
- **M19 — duplicate title 500'd leaking SQL; bogus status stored.** The
  handler uniquifies the slug (`title`, `title-2`, …) and `NewPost`
  validates `status` with `one_of("draft", "published")`.
- **M20 — `/admin/analytics` + `/admin/settings` 500'd.** View bugs:
  `p.page_views` → `p.views` (`PageVisit.views`); the settings view now
  iterates a sorted `Vec` of `{key, value}` rows because MiniJinja cannot
  unpack a HashMap in `{% for key, value in all %}`.
- **L3 — error pages / search echo user input.** Verified already-safe,
  not changed: the 404 HTML page never echoes the URL; the Inertia 404
  JSON carries the requested URL in its `url` field percent-encoded and
  JSON-escaped (framework-owned), and the `Error` page renders only
  status/message (React escapes text); `/api/search` echoes `q` inside a
  JSON string served as `application/json` with `nosniff`.
- **L4 — webhook listener logged customer PII.** `src/listeners/mod.rs`
  logged the whole `WebhookEvent` (`?other`); it now logs only the event
  kind (plus the invoice/subscription id for the two modelled events).
- **L6 — dump routes served stale cached 200s.** Moved out of the
  `cache_response` group in `src/routes/web.rs`.
- **L9 — assorted lows.** Missing settings key → 404 (was 200 null);
  `/old-blog/` redirect rule added (redirector is exact-match only);
  `tenants:create` now validates the DB URL up front (SQLite needs
  `?mode=rwc`); feed unknown `?format=` → RSS is by design, documented
  in the wiring table above; the sitemap is seeded at boot (`/` + `/blog`
  + the first 1000 published posts) so it no longer starts empty.

### Framework gotchas hit while wiring (not package READMEs, but a new user hits them)

- **`table.foreign_id("owner_id").constrained()` derives the referenced table by pluralizing
  the column name** → creates `REFERENCES owners (id)`, a nonexistent table. SQLite accepts
  the broken FK at migration time and only fails on INSERT ("no such table: main.owners").
  Fixed forward-only with migration `2026_12_03_000000_fix_teams_owner_fk.rs` using
  `.references("users")`. Also `#[model(table = "team_user")]` was needed on `TeamUser`
  (the derive would infer `team_users`, but the migration created `team_user`).
- **Command structs must be registered explicitly** (`commands.add::<T>()` in `with_commands`
  in `app.rs`); only `#[command]` functions are auto-discovered. `testbed:seed` was
  "unknown command" until registered. Same for `testbed:dispatch-demo` and
  `testbed:index-posts`.
- **Workflow tables need their own migration** (`laravel::workflow::tables!();` in
  `2026_12_03_000001_create_workflow_tables.rs`) before any workflow can start; all 5
  workflow tables must exist.
- **`.env`: `BCRYPT_ROUNDS` changed 12 → 4** — the default cost 12 made the 100-user seed
  take ~7 min in debug builds.
- **CSRF:** all POST forms need `{{ csrf_field() }}`; the token rotates on login, so a fresh
  token must be fetched from an authed page for post-login POSTs. Unauthenticated
  dashboard returns 401, not a 302 redirect.
- **Opening-hours:** `.monday("09:00-12:00,13:00-17:00")` is NOT accepted
  (`invalid time "12:00,13:00-17:00": expected HH:MM`); split days need
  `.day(Weekday::Mon, &["09:00-12:00", "13:00-17:00"])`.
- **CrawlSite under SQLite:** the worker logs "database is locked" warnings renewing job
  reservations; the job still completes.
- **Vite manifest error on error pages** (`unable to read the Vite manifest; run npm run
  build` — the frontend was never built; cosmetic, error pages still render with status).
- `laravel::now()` returns `ZonedDateTime` (jiff), not `Timestamp`; `.plus()` needs
  `use laravel::time::{Dates, ToSpan};` — the trait is `Dates`, not `ZonedDateTimeArithmetic`.
- `create!` / `update!` macros are NOT in the prelude — import them explicitly:
  `use laravel::model::{create, update};`.
- There is no `laravel::mail::Mail` type; send with `laravel::mail::to(&email).send(mailable).await?`.
- `social::redirect(provider)` is a SYNC function, not a handler — wrap it in an async handler.
- `Request` must be the handler's LAST argument; `Valid<T>` and `Request` cannot both be taken
  (use `ValidRequest<T>`).
- Notification `Mail`/`Sms` channels require the notifiable to implement `ReceivesMail`
  (`mail_address()`) / `ReceivesSms` (`sms_number()`) — the scaffold `User` implements neither;
  the testbed adds both in `src/models/user.rs` (SMS returns `None`: no phone numbers).
- `#[notification]` + `#[job]` / `#[workflow]` attribute placement and the `Inject<T>` extractor
  follow the bundled framework docs under `~/.cargo/registry/src/*/laravel-rust-0.1.4/docs/`.

