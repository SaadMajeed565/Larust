//! The health registry: run the registered checks and report.

use std::sync::{Arc, RwLock};

use crate::checks::{Check, CheckResult, HealthStatus};

/// The report of a full health run.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HealthReport {
    pub status: HealthStatus,
    pub results: Vec<CheckResult>,
}

impl HealthReport {
    /// Whether every check passed.
    pub fn is_healthy(&self) -> bool {
        self.status == HealthStatus::Ok
    }
}

/// Registry of health checks, in the shape of Spatie Health: register
/// checks, run them all, and read the worst status.
pub struct Health {
    checks: RwLock<Vec<Arc<dyn Check>>>,
}

impl Health {
    pub fn new() -> Self {
        Self {
            checks: RwLock::new(Vec::new()),
        }
    }

    pub fn register(&self, check: impl Check + 'static) {
        self.checks
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .push(Arc::new(check));
    }

    pub fn check_names(&self) -> Vec<String> {
        self.checks
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|c| c.name().to_string())
            .collect()
    }

    /// Run every registered check and report the worst status.
    pub async fn run_all(&self) -> HealthReport {
        let checks: Vec<Arc<dyn Check>> = self
            .checks
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mut results = Vec::with_capacity(checks.len());
        let mut status = HealthStatus::Ok;
        for check in checks {
            let result = check.run().await;
            status = status.worst(result.status);
            results.push(result);
        }
        HealthReport { status, results }
    }

    /// Run one check by name.
    pub async fn run(&self, name: &str) -> Option<CheckResult> {
        let checks: Vec<Arc<dyn Check>> = self
            .checks
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        for check in checks {
            if check.name() == name {
                return Some(check.run().await);
            }
        }
        None
    }
}

impl Default for Health {
    fn default() -> Self {
        Self::new()
    }
}
