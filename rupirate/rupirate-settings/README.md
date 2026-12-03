# rupirate-settings

Typed, cached key-value settings for Laravel Rust — the
[spatie/laravel-settings](https://github.com/spatie/laravel-settings) idea,
in Rust.

Settings live in a database table as JSON, are read through a typed API,
and are cached in memory so a hot setting costs no query.

**Important:** that cache is process-local. A write on one app instance
does not clear another instance's cache — call `clear_cache()` (or set
`SETTINGS_CACHE=false`) when multiple workers share the same table.

## Install

```toml
[dependencies]
rupirate-settings = { path = "../rupirate/rupirate-settings" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


Register the provider in `src/app.rs`:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_settings::SettingsServiceProvider);
})
```

Then run `migrate` once — the package ships a migration that creates the
`settings` table (`id`, `key` unique, `value` as JSON text).

## Usage

```rust
use laravel::container::Inject;
use rupirate_settings::Settings;

pub async fn show(settings: Inject<Settings>) -> laravel::Result<String> {
    settings.set("site.name", "Acme").await?;
    settings.set("site.users", 42).await?;
    settings.set("mail.from", MailFrom { name: "Acme".into(), address: "hi@acme.test".into() }).await?;

    let name: String = settings.get_or("site.name", "Untitled".into()).await?;
    Ok(name)
}
```

Values are any serializable type — strings, numbers, booleans, lists,
structs — stored as JSON and decoded back into the type you ask for.
Asking for the wrong type is an error, not a silent default.

```rust
// Read
let name: Option<String> = settings.get("site.name").await?;
let users: i64 = settings.get_or("site.users", 0).await?;
let has: bool = settings.has("site.name").await?;
let all: HashMap<String, serde_json::Value> = settings.all().await?;
let mail: HashMap<String, serde_json::Value> = settings.all_with_prefix("mail.").await?;

// Write
settings.set("site.name", "Acme").await?;
settings.set_many([("a", 1), ("b", 2)]).await?;

// Delete
settings.forget("site.name").await?;          // true when something was there
settings.forget_with_prefix("mail.").await?;  // count removed

// Cache
settings.clear_cache(); // next read loads the table again
```

Keys are dotted paths (`site.name`, `mail.from.address`); each segment is
letters, digits, `_` or `-`. Anything else is rejected.

## Console

```bash
laravel settings:list
laravel settings:get site.name
laravel settings:set site.name Acme        # JSON when it parses, else a string
laravel settings:set site.users 42
laravel settings:forget site.name
```

## Config

| Setting | Env | Default |
|---|---|---|
| `table` | `SETTINGS_TABLE` | `settings` |
| `cache` | `SETTINGS_CACHE` | `true` |
| `driver` | `SETTINGS_DRIVER` | `database` |

`driver` is `database` by default. Set it to `memory` for an in-memory
store — handy for tests, or for apps with no database (nothing persists
across restarts). With caching on, the first read loads the whole table;
writes update the cache, so it never goes stale.

Override in `src/config/` like any other section, or build a service
directly: `Settings::on_table("settings")`, `Settings::in_memory()`.
