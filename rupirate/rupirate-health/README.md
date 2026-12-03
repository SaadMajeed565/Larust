# rupirate-health

Application health checks with a JSON endpoint, for Laravel Rust.
A port of `spatie/laravel-health`.

## Install

```toml
[dependencies]
rupirate-health = "0.1"
```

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
