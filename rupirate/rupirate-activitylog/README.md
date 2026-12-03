# rupirate-activitylog

Audit log of model changes with diffs, for Laravel Rust.
A port of `spatie/laravel-activitylog`.

## Install

```toml
[dependencies]
rupirate-activitylog = { path = "../rupirate/rupirate-activitylog" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_activitylog::ActivityLogServiceProvider);
})
```

Run migrations (`laravel migrate`) to create the `activity_log` table.

## Usage

```rust
use laravel::container::Inject;
use rupirate_activitylog::{diff, ActivityLogger};

let logger = app.resolve::<ActivityLogger>().await;

// Fluent, in Spatie's shape:
logger
    .log("updated post")
    .performed_on("post", post.id)
    .caused_by("user", user.id)
    .with_properties(diff(&old_attributes, &new_attributes))
    .event("updated")
    .save()
    .await?;

// Or attach the changed attributes directly:
logger
    .log("created post")
    .performed_on("post", post.id)
    .caused_by("user", user.id)
    .with_changes(&old_map, &new_map)
    .save()
    .await?;

// Query it back:
let for_post = logger.activities_for("post", post.id, 25).await?;
let by_user = logger.activities_by("user", user.id, 25).await?;
let latest = logger.all(25).await?;
```

`diff(&old, &new)` returns `{"attributes": {...}, "old": {...}}` with
only the keys that changed, were added, or were removed.

## Commands

- `activitylog:clean` — delete entries older than the retention period.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `ACTIVITYLOG_DEFAULT_LOG` | `default` | Log name when an entry doesn't name one |
| `ACTIVITYLOG_RETENTION_DAYS` | `365` | Entries older than this are removed by `activitylog:clean` |
