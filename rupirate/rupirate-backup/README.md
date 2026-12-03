# rupirate-backup

App and database backups to local disk, for Laravel Rust.
A port of `spatie/laravel-backup`.

## Install

```toml
[dependencies]
rupirate-backup = { path = "../rupirate/rupirate-backup" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_backup::BackupServiceProvider);
})
```

## Usage

```rust
use laravel::container::Inject;
use rupirate_backup::Backup;

let backup = app.resolve::<Backup>().await;

let result = backup.run()?;
// BackupResult { path: "storage/app/backups/backup-20261202-110538.zip", size_bytes, files }

let backups = backup.list(); // newest first
let removed = backup.clean()?; // archives older than the retention
```

Schedule it in your app (e.g. a daily cron calling `./app backup:run`
and a weekly `./app backup:clean`).

## Commands

- `backup:run` — create a backup now.
- `backup:clean` — delete backups older than the retention period.
- `backup:list` — list existing backups.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `BACKUP_SOURCES` | `storage/app` | Comma-separated paths to include |
| `BACKUP_DESTINATION` | `storage/app/backups` | Directory archives are written to |
| `BACKUP_KEEP_DAYS` | `30` | Retention for `backup:clean` |
| `BACKUP_INCLUDE_DATABASE` | `true` | Include a database dump |
| `DATABASE_URL` | _(empty)_ | Used to locate the SQLite file for the dump |

The database dump currently copies the SQLite file when
`DATABASE_URL` is a `sqlite:` URL. Other drivers are skipped (the file
backup still runs) — a `pg_dump`/`mysqldump` driver is future work.
