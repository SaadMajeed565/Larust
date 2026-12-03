use laravel::config::Section;

/// Configuration for the schedule-monitor package.
#[derive(Clone, Section)]
pub struct ScheduleMonitorConfig {
    /// Minutes after a task's last successful run before it counts as
    /// overdue (when no per-task grace is set).
    #[env("SCHEDULE_MONITOR_GRACE_MINUTES", default = 60)]
    pub grace_minutes: u64,
    /// How many runs to keep per task (oldest runs are dropped).
    #[env("SCHEDULE_MONITOR_RETENTION_RUNS", default = 50)]
    pub retention_runs: usize,
}
