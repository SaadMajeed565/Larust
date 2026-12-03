# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `ScheduleMonitor` service: records runs from the scheduler's
  `ScheduledTaskStarting`/`Finished`/`Skipped`/`Failed` events,
  `check()` for NeverRan/Overdue/Failed, per-task grace overrides,
  retention cap.
- `MonitoredTaskFailed` event dispatched on failures.
- `GET /schedule-monitor` JSON route.
- `schedule-monitor:list` and `schedule-monitor:check` commands.
