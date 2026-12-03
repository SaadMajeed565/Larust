# rupirate-scramble

Auto-generated OpenAPI documentation for Laravel Rust, in the spirit of
[dedoc/scramble](https://github.com/dedoc/scramble) for Laravel PHP.

Scramble reads the application's route table and turns it into an
**OpenAPI 3.1** document. Every route appears automatically, with its path
parameters and a default `operationId` (the handler's path). An app adds
summaries, request/response schemas, tags, and security by registering
`Operation` metadata for a handler on the `Scramble` service.

## Install

```toml
[dependencies]
rupirate-scramble = { path = "../rupirate/rupirate-scramble" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_scramble::ScrambleServiceProvider);
})
```

## Usage

Export the document:

```bash
laravel scramble:export                 # writes openapi.json
laravel scramble:export --output docs/api.json
laravel scramble:export --ui            # also writes docs.html (Scalar UI)
```

Enrich a handler (in a `booted` callback or anywhere you hold the app):

```rust
use rupirate_scramble::{Operation, Scramble};

app.resolve::<Scramble>().await.operation(
    "app::http::handlers::users::store",
    Operation::new()
        .summary("Create a user")
        .tag("users")
        .request_body::<CreateUser>()
        .responds::<User>(201, "Created"),
);
```

`CreateUser` and `User` are ordinary structs deriving
`schemars::JsonSchema`; nested types are hoisted into
`components.schemas` and referenced with `$ref`. The handler path is the
one `route:list` shows for the route.

Build the document in code (tests, custom exporters):

```rust
let document = app.resolve::<Scramble>().await.document(&app);
let json = document.to_json();
```

## Configuration

A `ScrambleConfig` section, overridable in `src/config/` or the
environment:

| Field | Env | Default |
|---|---|---|
| `title` | `SCRAMBLE_TITLE` | `API Documentation` |
| `version` | `SCRAMBLE_VERSION` | `1.0.0` |
| `description` | `SCRAMBLE_DESCRIPTION` | _(empty)_ |
| `servers` | `SCRAMBLE_SERVERS` | _(empty)_ — comma-separated URLs |
| `output_path` | `SCRAMBLE_OUTPUT` | `openapi.json` |
| `exclude_paths` | `SCRAMBLE_EXCLUDE_PATHS` | `/docs,/docs/*,/up` |
| `bearer_auth` | `SCRAMBLE_BEARER_AUTH` | `false` — adds a `bearerAuth` scheme + global requirement |
| `ui_title` | `SCRAMBLE_UI_TITLE` | `API Documentation` |

Exclude patterns: `prefix/*` excludes a prefix, anything else excludes
one exact URI. `HEAD` methods are never documented (every `GET` route
already answers `HEAD`); `route:any` expands to the six standard methods.
Optional path parameters (`/users/{id?}`) expand into two paths, with
and without the segment.

## Why there is no live `GET /docs/api.json` route

Laravel Rust 0.1.4 exposes the route table on `Application`
(`app.routes()`, the same API `route:list` uses) but **not** to request
handlers: there is no `FromRequestParts` implementation for `Application`,
the `Context::part` accessor lives on an unexported trait, and the
`RouteTable` is not in request extensions. A package therefore cannot
serve a live docs endpoint that reads the routes. The export command is
the supported flow: run it (e.g. in CI or a deploy step) and serve the
generated file — or the `--ui` page — as a static asset. If a later
framework version exposes the route table to handlers, a live endpoint
can be added without changing the generator.

## What Scramble PHP does that this port does not (yet)

- No inference of validation rules or return types from handler
  signatures: Rust has no runtime reflection over handlers, so schemas
  come from the `schemars` types the app registers per handler.
- No live docs UI route (see above).
