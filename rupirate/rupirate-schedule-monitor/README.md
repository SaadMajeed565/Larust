# rupirate-schedule-monitor

Monitor scheduled tasks for Laravel Rust — Spatie
`spatie/laravel-schedule-monitor` style. The provider listens for the
scheduler's task events and records every run; ask the monitor which
tasks are failing or overdue.

## Install

```toml
[dependencies]
rupirate-schedule-monitor = { path = "../rupirate/rupirate-schedule-monitor" }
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
    providers.add(rupirate_schedule_monitor::ScheduleMonitorServiceProvider);
})
```

Runs are recorded automatically from the scheduler's
`ScheduledTaskStarting` / `Finished` / `Skipped` / `Failed` events.
A `GET /schedule-monitor` JSON route is registered too.

## Usage

```rust
use laravel::container::Inject;
use rupirate_schedule_monitor::ScheduleMonitor;

async fn health(monitor: Inject<ScheduleMonitor>) -> String {
    let issues = monitor.check();
    if issues.is_empty() {
        "All tasks healthy".to_string()
    } else {
        issues.iter().map(|i| i.describe()).collect::<Vec<_>>().join("\n")
    }
}
```

When a task fails, the monitor dispatches a `MonitoredTaskFailed` event —
listen for it to notify (mail, Slack, …):

```rust
use laravel::event::Event;
use rupirate_schedule_monitor::MonitoredTaskFailed;

events.listen(|event: Event<MonitoredTaskFailed>| async move {
    tracing::error!(task = %event.name, error = ?event.error, "Scheduled task failed");
});
```

## Commands

```bash
laravel schedule-monitor:list    # every task with its last run
laravel schedule-monitor:check   # exits non-zero when a task is failing or overdue
```

## Checks

- **NeverRan** — a task was seen starting/skipping but never finished
  successfully.
- **Overdue** — the last successful run is older than the grace period
  (default 60 minutes; per-task override with
  `monitor.set_grace("reports:daily", Duration::from_secs(3600))`).
- **Failed** — the most recent run failed.

## Config

| Setting | Env | Default |
|---|---|---|
| `grace_minutes` | `SCHEDULE_MONITOR_GRACE_MINUTES` | `60` |
| `retention_runs` | `SCHEDULE_MONITOR_RETENTION_RUNS` | `50` |

Runs are kept in memory (per process). For durable history across
restarts, persist `monitor.status()` from a scheduled callback.
