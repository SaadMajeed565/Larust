# rupirate-health

Application health checks with a JSON endpoint, for Laravel Rust.
A port of `spatie/laravel-health`.

## Install

```toml
[dependencies]
rupirate-health = { path = "../rupirate/rupirate-health" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_health::HealthServiceProvider);
})
```

## Usage

`GET /health` returns the report as JSON — `200` when healthy, `503`
when any check fails:

```json
{
  "status": "ok",
  "results": [
    { "name": "database", "status": "ok", "message": "Database connection is working." },
    { "name": "writable-directory", "status": "ok", "message": "Directory storage/app is writable." }
  ]
}
```

Register your own checks on the `Health` service:

```rust
use rupirate_health::{Check, CheckResult};

struct RedisCheck;
impl Check for RedisCheck {
    fn name(&self) -> &str { "redis" }
    fn run(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = CheckResult> + Send + '_>> {
        Box::pin(async move {
            // ... ping Redis ...
            CheckResult::ok("redis", "Redis is answering.")
        })
    }
}

app.resolve::<Health>().await.register(RedisCheck);
```

Built-in checks: `DatabaseCheck` (`SELECT 1`),
`WritableDirectoryCheck` (probe file), `EnvironmentCheck` (a variable
is set), `HttpCheck` (a URL answers 2xx).

## Commands

- `health:check` — run every check, print results, fail when any fails.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `HEALTH_DISK_PATH` | `storage/app` | Directory the writable-directory check verifies |
| `HEALTH_CHECK_DATABASE` | `true` | Register the database check by default |
