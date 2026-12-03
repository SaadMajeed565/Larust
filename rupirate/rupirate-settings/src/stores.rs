//! Where settings live: a database table, or plain memory.
//!
//! The [`SettingsStore`] trait is the seam between the typed [`Settings`]
//! service and its storage. [`DatabaseStore`] is the default — one row
//! per key, values as JSON text. [`MemoryStore`] keeps everything in a
//! `HashMap` and is handy for tests or for apps with no database.

use std::collections::HashMap;
use std::sync::RwLock;

use std::future::Future;

use laravel::db;
use serde_json::Value;

/// One row of the settings table.
#[derive(Debug, db::FromRow)]
struct SettingRow {
    key: String,
    value: String,
}

/// The storage a [`Settings`](crate::Settings) service reads and writes.
///
/// Every method is async because the database store is. Implementors must
/// be cheap to clone through an `Arc` — the service holds one behind an
/// `Arc`, so keep shared state behind locks, not in the struct itself.
pub trait SettingsStore: Send + Sync {
    /// All settings, as key → JSON value.
    fn all(&self) -> impl Future<Output = laravel::Result<HashMap<String, Value>>> + Send;

    /// One setting's JSON value, or `None`.
    fn get(&self, key: &str) -> impl Future<Output = laravel::Result<Option<Value>>> + Send;

    /// Write one setting, creating it when it doesn't exist yet.
    fn set(&self, key: &str, value: &Value) -> impl Future<Output = laravel::Result<()>> + Send;

    /// Delete one setting. Returns whether a row was there.
    fn forget(&self, key: &str) -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// The database store: one row per key in the configured table.
///
/// The table is created by the package's migration
/// (`database/migrations/2026_12_02_000000_create_settings_table.rs`):
/// `id`, `key` (unique), `value` (JSON text). Values are stored as JSON
/// so any serializable type round-trips.
#[derive(Debug, Clone)]
pub struct DatabaseStore {
    table: String,
}

impl DatabaseStore {
    /// A store reading the given table.
    pub fn new(table: impl Into<String>) -> Self {
        Self { table: table.into() }
    }

    fn table(&self) -> db::Builder {
        db::table(self.table.as_str())
    }
}

impl SettingsStore for DatabaseStore {
    async fn all(&self) -> laravel::Result<HashMap<String, Value>> {
        let rows = self.table().get::<SettingRow>().await?;
        let mut out = HashMap::with_capacity(rows.len());
        for row in rows {
            let value: Value = serde_json::from_str(&row.value)
                .map_err(|error| laravel::Error::msg(format!("setting `{}` has invalid JSON: {error}", row.key)))?;
            out.insert(row.key, value);
        }
        Ok(out)
    }

    async fn get(&self, key: &str) -> laravel::Result<Option<Value>> {
        let row = self
            .table()
            .filter(db::col("key").eq(key))
            .first::<SettingRow>()
            .await?;
        match row {
            None => Ok(None),
            Some(row) => {
                let value: Value = serde_json::from_str(&row.value)
                    .map_err(|error| laravel::Error::msg(format!("setting `{key}` has invalid JSON: {error}")))?;
                Ok(Some(value))
            }
        }
    }

    async fn set(&self, key: &str, value: &Value) -> laravel::Result<()> {
        let json = serde_json::to_string(value)
            .map_err(|error| laravel::Error::msg(format!("setting `{key}` can't be stored as JSON: {error}")))?;
        self.table()
            .update_or_insert(db::values! { key: key }, db::values! { value: json })
            .await?;
        Ok(())
    }

    async fn forget(&self, key: &str) -> laravel::Result<bool> {
        let deleted = self
            .table()
            .filter(db::col("key").eq(key))
            .delete()
            .await?;
        Ok(deleted > 0)
    }
}

/// The memory store: everything in a `HashMap`, gone on restart.
///
/// Useful for tests, and for apps with no database (`SETTINGS_DRIVER=memory`).
#[derive(Debug, Default)]
pub struct MemoryStore {
    values: RwLock<HashMap<String, Value>>,
}

impl MemoryStore {
    /// An empty memory store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl SettingsStore for MemoryStore {
    async fn all(&self) -> laravel::Result<HashMap<String, Value>> {
        Ok(self.values.read().unwrap_or_else(|e| e.into_inner()).clone())
    }

    async fn get(&self, key: &str) -> laravel::Result<Option<Value>> {
        Ok(self.values.read().unwrap_or_else(|e| e.into_inner()).get(key).cloned())
    }

    async fn set(&self, key: &str, value: &Value) -> laravel::Result<()> {
        self.values
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.to_owned(), value.clone());
        Ok(())
    }

    async fn forget(&self, key: &str) -> laravel::Result<bool> {
        Ok(self
            .values
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(key)
            .is_some())
    }
}
