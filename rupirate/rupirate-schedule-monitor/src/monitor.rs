use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime};

use laravel::schedule::{TaskInfo, TaskResult};
use serde::Serialize;

use crate::config::ScheduleMonitorConfig;

/// How one run of a task ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum RunStatus {
    Started,
    Finished,
    Failed,
    Skipped,
}

/// One recorded run of a scheduled task.
#[derive(Clone, Debug, Serialize)]
pub struct TaskRun {
    /// Task name (from `Task::name`, or the command line).
    pub name: String,
    /// How the run ended.
    pub status: RunStatus,
    /// When the run started.
    pub started_at: SystemTime,
    /// How long the run took, in milliseconds.
    pub duration_ms: Option<u64>,
    /// Exit code, when the scheduler reported one.
    pub exit_code: Option<i32>,
    /// Error message, when the run failed.
    pub error: Option<String>,
}

/// Current status of one monitored task, for JSON/CLI display.
#[derive(Clone, Debug, Serialize)]
pub struct TaskStatus {
    pub name: String,
    pub expression: String,
    pub last_status: Option<RunStatus>,
    pub last_run_seconds_ago: Option<u64>,
    pub last_duration_ms: Option<u64>,
    pub last_error: Option<String>,
    pub runs: usize,
}

/// A problem the monitor found with a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MonitorIssue {
    /// The task has never run successfully.
    NeverRan { name: String },
    /// The last successful run is older than the grace period.
    Overdue { name: String, last_success_secs_ago: u64 },
    /// The last run failed.
    Failed { name: String, error: Option<String> },
}

impl MonitorIssue {
    /// Human-readable description.
    pub fn describe(&self) -> String {
        match self {
            MonitorIssue::NeverRan { name } => format!("{name} has never run"),
            MonitorIssue::Overdue {
                name,
                last_success_secs_ago,
            } => format!(
                "{name} last ran successfully {last_success_secs_ago}s ago (overdue)"
            ),
            MonitorIssue::Failed { name, error } => match error {
                Some(error) => format!("{name} failed: {error}"),
                None => format!("{name} failed"),
            },
        }
    }
}

/// Dispatched when a monitored task fails, so applications can notify
/// (mail, Slack, ...) by listening for it.
#[derive(Clone, Debug)]
pub struct MonitoredTaskFailed {
    pub name: String,
    pub error: Option<String>,
}

/// Records scheduled-task runs (from the scheduler's events) and answers
/// "which tasks are failing or overdue?".
#[derive(Clone, Debug)]
pub struct ScheduleMonitor {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    runs: RwLock<HashMap<String, Vec<TaskRun>>>,
    expressions: RwLock<HashMap<String, String>>,
    graces: RwLock<HashMap<String, Duration>>,
    grace: Duration,
    retention: usize,
}

impl ScheduleMonitor {
    /// Build from the package config section.
    pub fn new(config: &ScheduleMonitorConfig) -> Self {
        Self {
            inner: Arc::new(Inner {
                runs: RwLock::new(HashMap::new()),
                expressions: RwLock::new(HashMap::new()),
                graces: RwLock::new(HashMap::new()),
                grace: Duration::from_secs(config.grace_minutes.max(1) * 60),
                retention: config.retention_runs.max(1),
            }),
        }
    }

    /// Override the grace period for one task.
    pub fn set_grace(&self, name: impl Into<String>, grace: Duration) {
        self.inner
            .graces
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name.into(), grace);
    }

    fn grace_for(&self, name: &str) -> Duration {
        self.inner
            .graces
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .copied()
            .unwrap_or(self.inner.grace)
    }

    /// Record a task starting (from `ScheduledTaskStarting`).
    pub fn record_start(&self, task: &TaskInfo) {
        self.record_started(&task.name, &task.expression, SystemTime::now());
    }

    /// Record a task starting, by name (same as [`Self::record_start`]
    /// but callable without a framework `TaskInfo`).
    pub fn record_started(&self, name: &str, expression: &str, at: SystemTime) {
        self.record(TaskRun {
            name: name.to_string(),
            status: RunStatus::Started,
            started_at: at,
            duration_ms: None,
            exit_code: None,
            error: None,
        });
        self.inner
            .expressions
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name.to_string(), expression.to_string());
    }

    /// Record a task finishing (from `ScheduledTaskFinished`).
    pub fn record_finish(&self, result: &TaskResult) {
        let error = result.error.as_ref().map(|e| e.to_string());
        let status = if result.error.is_some() || result.exit_code.is_some_and(|c| c != 0) {
            RunStatus::Failed
        } else {
            RunStatus::Finished
        };
        self.record_finished_outcome(
            &result.task.name,
            status,
            result.exit_code,
            error.clone(),
            result.duration.as_millis() as u64,
            SystemTime::now(),
        );
        if status == RunStatus::Failed {
            self.dispatch_failed(&result.task.name, error);
        }
    }

    /// Record a task being skipped (from `ScheduledTaskSkipped`).
    pub fn record_skip(&self, task: &TaskInfo) {
        self.record_skipped(&task.name);
    }

    /// Record a task being skipped, by name (same as [`Self::record_skip`]
    /// but callable without a framework `TaskInfo`).
    pub fn record_skipped(&self, name: &str) {
        self.record(TaskRun {
            name: name.to_string(),
            status: RunStatus::Skipped,
            started_at: SystemTime::now(),
            duration_ms: None,
            exit_code: None,
            error: None,
        });
    }

    /// Record a task failing (from `ScheduledTaskFailed`).
    pub fn record_failure(&self, result: &TaskResult) {
        let error = result.error.as_ref().map(|e| e.to_string());
        self.record_finished_outcome(
            &result.task.name,
            RunStatus::Failed,
            result.exit_code,
            error.clone(),
            result.duration.as_millis() as u64,
            SystemTime::now(),
        );
        self.dispatch_failed(&result.task.name, error);
    }

    /// Record a finished run directly (used by tests and by the event
    /// recorders above). `at` is the finish time, so tests can place runs
    /// in the past.
    pub fn record_finished_outcome(
        &self,
        name: &str,
        status: RunStatus,
        exit_code: Option<i32>,
        error: Option<String>,
        duration_ms: u64,
        at: SystemTime,
    ) {
        self.record(TaskRun {
            name: name.to_string(),
            status,
            started_at: at,
            duration_ms: Some(duration_ms),
            exit_code,
            error,
        });
    }

    fn dispatch_failed(&self, name: &str, error: Option<String>) {
        // Best effort: listeners are optional; never fail recording.
        let _ = laravel::event::dispatch_background(MonitoredTaskFailed {
            name: name.to_string(),
            error,
        });
    }

    fn record(&self, run: TaskRun) {
        let mut runs = self.inner.runs.write().unwrap_or_else(|e| e.into_inner());
        let entry = runs.entry(run.name.clone()).or_default();
        entry.push(run);
        let retention = self.inner.retention;
        if entry.len() > retention {
            let excess = entry.len() - retention;
            entry.drain(..excess);
        }
    }

    /// All runs recorded for a task, oldest first.
    pub fn runs(&self, name: &str) -> Vec<TaskRun> {
        self.inner
            .runs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .cloned()
            .unwrap_or_default()
    }

    /// The most recent run of a task, if any.
    pub fn last_run(&self, name: &str) -> Option<TaskRun> {
        self.runs(name).into_iter().last()
    }

    /// Names of every task seen so far.
    pub fn task_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .inner
            .runs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        names.sort();
        names
    }

    /// Current status of every monitored task.
    pub fn status(&self) -> Vec<TaskStatus> {
        let now = SystemTime::now();
        self.task_names()
            .iter()
            .map(|name| {
                let runs = self.runs(name);
                let last = runs.last();
                TaskStatus {
                    name: name.clone(),
                    expression: self
                        .inner
                        .expressions
                        .read()
                        .unwrap_or_else(|e| e.into_inner())
                        .get(name)
                        .cloned()
                        .unwrap_or_default(),
                    last_status: last.map(|r| r.status),
                    last_run_seconds_ago: last.and_then(|r| {
                        now.duration_since(r.started_at).ok().map(|d| d.as_secs())
                    }),
                    last_duration_ms: last.and_then(|r| r.duration_ms),
                    last_error: last.and_then(|r| r.error.clone()),
                    runs: runs.len(),
                }
            })
            .collect()
    }

    /// Problems: tasks that never ran, are overdue, or last failed.
    pub fn check(&self) -> Vec<MonitorIssue> {
        let now = SystemTime::now();
        let mut issues = Vec::new();
        for name in self.task_names() {
            let runs = self.runs(&name);
            let last_success = runs
                .iter()
                .rev()
                .find(|r| r.status == RunStatus::Finished);
            match last_success {
                None => {
                    if runs.iter().any(|r| r.status == RunStatus::Failed) {
                        issues.push(MonitorIssue::Failed {
                            name: name.clone(),
                            error: runs
                                .iter()
                                .rev()
                                .find(|r| r.status == RunStatus::Failed)
                                .and_then(|r| r.error.clone()),
                        });
                    } else {
                        issues.push(MonitorIssue::NeverRan { name: name.clone() });
                    }
                }
                Some(last) => {
                    if let Ok(age) = now.duration_since(last.started_at) {
                        if age > self.grace_for(&name) {
                            issues.push(MonitorIssue::Overdue {
                                name: name.clone(),
                                last_success_secs_ago: age.as_secs(),
                            });
                        }
                    }
                    if let Some(latest) = runs.last() {
                        if latest.status == RunStatus::Failed {
                            issues.push(MonitorIssue::Failed {
                                name: name.clone(),
                                error: latest.error.clone(),
                            });
                        }
                    }
                }
            }
        }
        issues
    }
}

/// Event listeners the provider registers. Kept public so tests can call
/// them directly if needed.
pub mod listeners {
    use laravel::container::Inject;
    use laravel::event::Event;
    use laravel::schedule::events::{
        ScheduledTaskFailed, ScheduledTaskFinished, ScheduledTaskSkipped,
        ScheduledTaskStarting,
    };

    use super::ScheduleMonitor;

    /// Record a `ScheduledTaskStarting` event.
    pub async fn starting(
        event: Event<ScheduledTaskStarting>,
        monitor: Inject<ScheduleMonitor>,
    ) {
        monitor.record_start(&event.task);
    }

    /// Record a `ScheduledTaskFinished` event.
    pub async fn finished(
        event: Event<ScheduledTaskFinished>,
        monitor: Inject<ScheduleMonitor>,
    ) {
        monitor.record_finish(&event.result);
    }

    /// Record a `ScheduledTaskSkipped` event.
    pub async fn skipped(
        event: Event<ScheduledTaskSkipped>,
        monitor: Inject<ScheduleMonitor>,
    ) {
        monitor.record_skip(&event.task);
    }

    /// Record a `ScheduledTaskFailed` event.
    pub async fn failed(
        event: Event<ScheduledTaskFailed>,
        monitor: Inject<ScheduleMonitor>,
    ) {
        monitor.record_failure(&event.result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor() -> ScheduleMonitor {
        ScheduleMonitor::new(&ScheduleMonitorConfig {
            grace_minutes: 60,
            retention_runs: 5,
        })
    }

    #[test]
    fn successful_run_is_not_an_issue() {
        let monitor = monitor();
        monitor.record_finished_outcome(
            "emails:send",
            RunStatus::Finished,
            Some(0),
            None,
            120,
            SystemTime::now(),
        );
        assert!(monitor.check().is_empty());
        assert_eq!(monitor.last_run("emails:send").unwrap().status, RunStatus::Finished);
    }

    #[test]
    fn failed_run_is_reported() {
        let monitor = monitor();
        monitor.record_finished_outcome(
            "emails:send",
            RunStatus::Failed,
            Some(1),
            Some("SMTP down".to_string()),
            30,
            SystemTime::now(),
        );
        let issues = monitor.check();
        assert_eq!(issues.len(), 1);
        assert!(matches!(issues[0], MonitorIssue::Failed { .. }));
        assert!(issues[0].describe().contains("SMTP down"));
    }

    #[test]
    fn overdue_run_is_reported() {
        let monitor = monitor();
        let two_hours_ago = SystemTime::now() - Duration::from_secs(2 * 3600);
        monitor.record_finished_outcome(
            "reports:daily",
            RunStatus::Finished,
            Some(0),
            None,
            500,
            two_hours_ago,
        );
        let issues = monitor.check();
        assert_eq!(issues.len(), 1);
        assert!(matches!(issues[0], MonitorIssue::Overdue { .. }));
    }

    #[test]
    fn retention_caps_stored_runs() {
        let monitor = monitor();
        for _ in 0..8 {
            monitor.record_finished_outcome(
                "tick",
                RunStatus::Finished,
                Some(0),
                None,
                1,
                SystemTime::now(),
            );
        }
        assert_eq!(monitor.runs("tick").len(), 5);
    }
}
