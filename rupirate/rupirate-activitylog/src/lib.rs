//! Activitylog — audit log of model changes with diffs.
//!
//! An `ActivityLogger` service records who did what to which model, with
//! the changed attributes as a diff, in the shape of Spatie Activitylog.

pub mod activity;
pub mod commands;
pub mod config;
pub mod logger;
pub mod provider;

pub use activity::{diff, Activity};
pub use config::ActivityLogConfig;
pub use logger::{ActivityLogger, LogEntry};
pub use provider::ActivityLogServiceProvider;
