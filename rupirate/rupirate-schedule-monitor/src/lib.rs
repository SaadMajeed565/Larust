//! Schedule Monitor — watch Laravel Rust scheduled tasks.
//!
//! Spatie `spatie/laravel-schedule-monitor` style: the provider listens
//! for the scheduler's `ScheduledTaskStarting` / `Finished` / `Skipped` /
//! `Failed` events and records every run. Ask the monitor which tasks are
//! failing or overdue:
//!
//! ```ignore
//! let issues = monitor.check();
//! ```

pub mod commands;
pub mod config;
pub mod http;
pub mod monitor;
pub mod provider;

pub use config::ScheduleMonitorConfig;
pub use monitor::{
    MonitorIssue, MonitoredTaskFailed, RunStatus, ScheduleMonitor, TaskRun, TaskStatus,
};
pub use provider::ScheduleMonitorServiceProvider;
