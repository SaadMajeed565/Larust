//! The activity logger service.

use laravel::db;
use serde_json::{Map, Value};

use crate::activity::{diff, Activity};

/// Log who did what to which model, with the changed attributes.
///
/// Fluent, in Spatie Activitylog's shape:
///
/// ```ignore
/// logger
///     .log("updated post")
///     .performed_on("post", post.id)
///     .caused_by("user", user.id)
///     .with_properties(diff(&old, &new))
///     .event("updated")
///     .save()
///     .await?;
/// ```
pub struct ActivityLogger {
    default_log: String,
    retention_days: u32,
}

impl ActivityLogger {
    pub fn new(default_log: impl Into<String>, retention_days: u32) -> Self {
        Self {
            default_log: default_log.into(),
            retention_days,
        }
    }

    pub fn retention_days(&self) -> u32 {
        self.retention_days
    }

    /// Start a log entry with a description.
    pub fn log(&self, description: impl Into<String>) -> LogEntry<'_> {
        LogEntry {
            logger: self,
            log_name: None,
            description: description.into(),
            subject_type: None,
            subject_id: None,
            causer_type: None,
            causer_id: None,
            properties: None,
            event: None,
        }
    }

    /// All activities, newest first.
    pub async fn all(&self, limit: i64) -> laravel::Result<Vec<Activity>> {
        db::query!(
            "SELECT id, log_name, description, subject_type, subject_id, causer_type, causer_id, properties, event, created_at, updated_at FROM activity_log ORDER BY id DESC LIMIT {limit}"
        )
        .select_as::<Activity>()
        .await
    }

    /// Activities performed on one model, newest first.
    pub async fn activities_for(
        &self,
        subject_type: &str,
        subject_id: i64,
        limit: i64,
    ) -> laravel::Result<Vec<Activity>> {
        db::query!(
            "SELECT id, log_name, description, subject_type, subject_id, causer_type, causer_id, properties, event, created_at, updated_at FROM activity_log WHERE subject_type = {subject_type} AND subject_id = {subject_id} ORDER BY id DESC LIMIT {limit}"
        )
        .select_as::<Activity>()
        .await
    }

    /// Activities caused by one model (usually a user), newest first.
    pub async fn activities_by(
        &self,
        causer_type: &str,
        causer_id: i64,
        limit: i64,
    ) -> laravel::Result<Vec<Activity>> {
        db::query!(
            "SELECT id, log_name, description, subject_type, subject_id, causer_type, causer_id, properties, event, created_at, updated_at FROM activity_log WHERE causer_type = {causer_type} AND causer_id = {causer_id} ORDER BY id DESC LIMIT {limit}"
        )
        .select_as::<Activity>()
        .await
    }

    /// Delete entries older than the configured retention. Returns the
    /// number of rows removed.
    pub async fn clean(&self) -> laravel::Result<u64> {
        // Compare epoch seconds in Rust so the cleanup works the same on
        // every database driver.
        let cutoff = laravel::now().timestamp().as_second() - self.retention_days as i64 * 86_400;
        let rows = db::query!("SELECT id, created_at FROM activity_log")
            .select_as::<ActivityAge>()
            .await?;
        let mut deleted = 0u64;
        for row in rows {
            if row.created_at.as_second() < cutoff {
                let id = row.id;
                deleted += db::query!("DELETE FROM activity_log WHERE id = {id}")
                    .delete()
                    .await?;
            }
        }
        Ok(deleted)
    }
}

/// One log entry being built. Call `.save().await` to write it.
pub struct LogEntry<'a> {
    logger: &'a ActivityLogger,
    log_name: Option<String>,
    description: String,
    subject_type: Option<String>,
    subject_id: Option<i64>,
    causer_type: Option<String>,
    causer_id: Option<i64>,
    properties: Option<Value>,
    event: Option<String>,
}

impl<'a> LogEntry<'a> {
    pub fn in_log(mut self, log_name: impl Into<String>) -> Self {
        self.log_name = Some(log_name.into());
        self
    }

    /// The model the activity was performed on.
    pub fn performed_on(mut self, subject_type: impl Into<String>, subject_id: i64) -> Self {
        self.subject_type = Some(subject_type.into());
        self.subject_id = Some(subject_id);
        self
    }

    /// The model that caused the activity (usually the acting user).
    pub fn caused_by(mut self, causer_type: impl Into<String>, causer_id: i64) -> Self {
        self.causer_type = Some(causer_type.into());
        self.causer_id = Some(causer_id);
        self
    }

    pub fn with_properties(mut self, properties: Value) -> Self {
        self.properties = Some(properties);
        self
    }

    /// Attach the changed attributes as `{"attributes": ..., "old": ...}`,
    /// computed from the before/after maps.
    pub fn with_changes(mut self, old: &Map<String, Value>, new: &Map<String, Value>) -> Self {
        self.properties = Some(diff(old, new));
        self
    }

    pub fn event(mut self, event: impl Into<String>) -> Self {
        self.event = Some(event.into());
        self
    }

    pub async fn save(self) -> laravel::Result<Activity> {
        let log_name = self
            .log_name
            .unwrap_or_else(|| self.logger.default_log.clone());
        let now = laravel::now().timestamp();
        let properties = self.properties.map(|p| p.to_string());
        let (description, subject_type, subject_id, causer_type, causer_id, event) = (
            self.description,
            self.subject_type,
            self.subject_id,
            self.causer_type,
            self.causer_id,
            self.event,
        );
        let id: Option<i64> = db::query!(
            "INSERT INTO activity_log (log_name, description, subject_type, subject_id, causer_type, causer_id, properties, event, created_at, updated_at) VALUES ({log_name}, {description}, {subject_type}, {subject_id}, {causer_type}, {causer_id}, {properties}, {event}, {now}, {now}) RETURNING id"
        )
        .insert_returning_id()
        .await?;
        let id = id.ok_or_else(|| laravel::Error::msg("activity insert returned no id"))?;
        let found = db::query!(
            "SELECT id, log_name, description, subject_type, subject_id, causer_type, causer_id, properties, event, created_at, updated_at FROM activity_log WHERE id = {id}"
        )
        .select_one_as::<Activity>()
        .await?;
        found.ok_or_else(|| laravel::Error::msg("activity row disappeared after insert"))
    }
}

/// Just the columns `clean` needs to read.
#[derive(Debug, laravel::db::FromRow)]
struct ActivityAge {
    id: i64,
    created_at: laravel::time::Timestamp,
}
