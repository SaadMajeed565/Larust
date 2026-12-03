//! Health — application health checks with a JSON endpoint.
//!
//! A `Health` registry runs `Check`s (database, writable directory,
//! environment, HTTP, or your own) and reports the worst status, in the
//! shape of Spatie Health. Served at `GET /health`, runnable with
//! `health:check`.

pub mod checks;
pub mod commands;
pub mod config;
pub mod health;
pub mod http;
pub mod provider;

pub use checks::{
    Check, CheckResult, DatabaseCheck, EnvironmentCheck, HealthStatus, HttpCheck,
    WritableDirectoryCheck,
};
pub use config::HealthConfig;
pub use health::{Health, HealthReport};
pub use provider::HealthServiceProvider;
