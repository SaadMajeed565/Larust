//! Health checks: what a check is, its result, and the built-ins.

use std::future::Future;
use std::pin::Pin;

use laravel::db;
use laravel::http::client;
use laravel::time::ToSpan;

/// Bound HTTP health probes so a hung upstream cannot stall `/health`.
const HTTP_CHECK_TIMEOUT_SECS: i64 = 5;

/// The outcome of one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Ok,
    Warning,
    Failed,
}

impl HealthStatus {
    /// The worse of two statuses: Failed > Warning > Ok.
    pub fn worst(self, other: Self) -> Self {
        match (self, other) {
            (Self::Failed, _) | (_, Self::Failed) => Self::Failed,
            (Self::Warning, _) | (_, Self::Warning) => Self::Warning,
            _ => Self::Ok,
        }
    }
}

/// The result of running one check.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CheckResult {
    pub name: String,
    pub status: HealthStatus,
    pub message: String,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub details: serde_json::Value,
}

impl CheckResult {
    pub fn ok(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: HealthStatus::Ok,
            message: message.into(),
            details: serde_json::Value::Null,
        }
    }

    pub fn warning(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: HealthStatus::Warning,
            message: message.into(),
            details: serde_json::Value::Null,
        }
    }

    pub fn failed(name: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status: HealthStatus::Failed,
            message: message.into(),
            details: serde_json::Value::Null,
        }
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = details;
        self
    }
}

/// One health check. Implement this for custom checks and register them
/// on the `Health` service.
pub trait Check: Send + Sync {
    fn name(&self) -> &str;
    fn run(&self) -> Pin<Box<dyn Future<Output = CheckResult> + Send + '_>>;
}

/// Verifies the database answers `SELECT 1`.
pub struct DatabaseCheck;

impl Check for DatabaseCheck {
    fn name(&self) -> &str {
        "database"
    }

    fn run(&self) -> Pin<Box<dyn Future<Output = CheckResult> + Send + '_>> {
        Box::pin(async move {
            match db::query!("SELECT 1").scalar::<i64>().await {
                Ok(Some(1)) => CheckResult::ok("database", "Database connection is working."),
                Ok(_) => CheckResult::failed(
                    "database",
                    "Database returned an unexpected result for SELECT 1.",
                ),
                Err(e) => CheckResult::failed("database", format!("Database query failed: {e}")),
            }
        })
    }
}

/// Verifies a directory exists and is writable (creates and deletes a
/// probe file).
pub struct WritableDirectoryCheck {
    path: String,
}

impl WritableDirectoryCheck {
    pub fn new(path: impl Into<String>) -> Self {
        Self { path: path.into() }
    }
}

impl Check for WritableDirectoryCheck {
    fn name(&self) -> &str {
        "writable-directory"
    }

    fn run(&self) -> Pin<Box<dyn Future<Output = CheckResult> + Send + '_>> {
        let path = self.path.clone();
        Box::pin(async move {
            let dir = std::path::Path::new(&path);
            if !dir.is_dir() {
                return CheckResult::failed(
                    "writable-directory",
                    format!("Directory {path} does not exist."),
                );
            }
            let probe = dir.join(format!(".health-probe-{}", std::process::id()));
            match std::fs::write(&probe, b"health") {
                Ok(()) => {
                    let _ = std::fs::remove_file(&probe);
                    CheckResult::ok(
                        "writable-directory",
                        format!("Directory {path} is writable."),
                    )
                }
                Err(e) => CheckResult::failed(
                    "writable-directory",
                    format!("Directory {path} is not writable: {e}"),
                ),
            }
        })
    }
}

/// Verifies an environment variable is set (and non-empty).
pub struct EnvironmentCheck {
    var: String,
}

impl EnvironmentCheck {
    pub fn new(var: impl Into<String>) -> Self {
        Self { var: var.into() }
    }
}

impl Check for EnvironmentCheck {
    fn name(&self) -> &str {
        "environment"
    }

    fn run(&self) -> Pin<Box<dyn Future<Output = CheckResult> + Send + '_>> {
        let var = self.var.clone();
        Box::pin(async move {
            match std::env::var(&var) {
                Ok(value) if !value.is_empty() => {
                    CheckResult::ok("environment", format!("Environment variable {var} is set."))
                }
                _ => CheckResult::failed(
                    "environment",
                    format!("Environment variable {var} is not set."),
                ),
            }
        })
    }
}

/// Verifies a URL answers with a 2xx status.
pub struct HttpCheck {
    url: String,
}

impl HttpCheck {
    pub fn new(url: impl Into<String>) -> Self {
        Self { url: url.into() }
    }
}

impl Check for HttpCheck {
    fn name(&self) -> &str {
        "http"
    }

    fn run(&self) -> Pin<Box<dyn Future<Output = CheckResult> + Send + '_>> {
        let url = self.url.clone();
        Box::pin(async move {
            match client::get(url.clone())
                .timeout(HTTP_CHECK_TIMEOUT_SECS.seconds())
                .send()
                .await
            {
                Ok(response) if response.successful() => {
                    CheckResult::ok("http", format!("{} answered {}.", url, response.status()))
                        .with_details(serde_json::json!({ "status": response.status().as_u16() }))
                }
                Ok(response) => {
                    CheckResult::failed("http", format!("{} answered {}.", url, response.status()))
                }
                Err(e) => CheckResult::failed("http", format!("Request to {url} failed: {e}")),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn writable_directory_check_passes_and_fails() {
        let dir = std::env::temp_dir().join("rupirate-health-test-writable");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let check = WritableDirectoryCheck::new(dir.to_string_lossy());
        assert_eq!(check.run().await.status, HealthStatus::Ok);
        assert!(std::fs::read_dir(&dir).unwrap().next().is_none());

        let missing = WritableDirectoryCheck::new(dir.join("nope").to_string_lossy());
        assert_eq!(missing.run().await.status, HealthStatus::Failed);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn environment_check_reads_vars() {
        std::env::set_var("RUPIRATE_HEALTH_TEST_VAR", "yes");
        let check = EnvironmentCheck::new("RUPIRATE_HEALTH_TEST_VAR");
        assert_eq!(check.run().await.status, HealthStatus::Ok);
        let missing = EnvironmentCheck::new("RUPIRATE_HEALTH_TEST_VAR_DEFINITELY_MISSING");
        assert_eq!(missing.run().await.status, HealthStatus::Failed);
    }

    #[test]
    fn worst_status() {
        assert_eq!(
            HealthStatus::Ok.worst(HealthStatus::Warning),
            HealthStatus::Warning
        );
        assert_eq!(
            HealthStatus::Warning.worst(HealthStatus::Failed),
            HealthStatus::Failed
        );
        assert_eq!(HealthStatus::Ok.worst(HealthStatus::Ok), HealthStatus::Ok);
    }
}
