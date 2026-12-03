//! The typed settings service: `get` / `set` / `has` / `forget` / `all`.
//!
//! Values are any serializable type — strings, numbers, booleans, lists,
//! structs — stored as JSON. Keys are dotted paths (`site.name`,
//! `mail.from.address`); read them back with the same key and the type
//! you stored, or ask for a default instead.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::config::SettingsConfig;
use crate::stores::{DatabaseStore, MemoryStore, SettingsStore};

/// Why a settings call failed.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    /// The key isn't a valid dotted path (see [`validate_key`]).
    #[error("invalid settings key `{0}`: keys are dotted paths of letters, digits, `_` and `-`")]
    InvalidKey(String),
    /// A prefix for [`Settings::forget_with_prefix`] / [`Settings::all_with_prefix`] is empty
    /// or contains characters that aren't allowed in keys.
    #[error("invalid settings prefix `{0}`: prefixes must be non-empty dotted paths (a trailing `.` is allowed)")]
    InvalidPrefix(String),
}

/// The settings service. Resolve it from the container, or build one
/// in-memory for tests:
///
/// ```rust
/// # tokio::runtime::Runtime::new().unwrap().block_on(async {
/// use rupirate_settings::Settings;
///
/// let settings = Settings::in_memory();
/// assert_eq!(
///     settings.get_or("site.name", "Untitled".to_owned()).await.unwrap(),
///     "Untitled"
/// );
/// settings.set("site.name", "Acme").await.unwrap();
/// assert_eq!(
///     settings.get_or("site.name", "Untitled".to_owned()).await.unwrap(),
///     "Acme"
/// );
/// # });
/// ```
///
/// **Cache scope:** the in-memory cache is process-local. A `set` /
/// `forget` on one instance does not invalidate another process's cache
/// — call [`clear_cache`](Self::clear_cache) (or disable caching) when
/// settings are shared across workers.
pub struct Settings {
    store: Store,
    cache_enabled: bool,
    cache: RwLock<Option<HashMap<String, Value>>>,
    /// Bumped on every write so a concurrent `all()` cannot insert a
    /// snapshot that was loaded before the write.
    cache_generation: AtomicU64,
}

/// The storage behind a [`Settings`] service.
enum Store {
    Database(DatabaseStore),
    Memory(MemoryStore),
}

impl SettingsStore for Store {
    async fn all(&self) -> laravel::Result<HashMap<String, Value>> {
        match self {
            Store::Database(store) => store.all().await,
            Store::Memory(store) => store.all().await,
        }
    }

    async fn get(&self, key: &str) -> laravel::Result<Option<Value>> {
        match self {
            Store::Database(store) => store.get(key).await,
            Store::Memory(store) => store.get(key).await,
        }
    }

    async fn set(&self, key: &str, value: &Value) -> laravel::Result<()> {
        match self {
            Store::Database(store) => store.set(key, value).await,
            Store::Memory(store) => store.set(key, value).await,
        }
    }

    async fn forget(&self, key: &str) -> laravel::Result<bool> {
        match self {
            Store::Database(store) => store.forget(key).await,
            Store::Memory(store) => store.forget(key).await,
        }
    }
}

impl Settings {
    /// Build from the package config: picks the store from `driver`,
    /// the table from `table`, and caching from `cache`.
    pub fn new(config: SettingsConfig) -> Self {
        let store = match config.driver.as_str() {
            "memory" => Store::Memory(MemoryStore::new()),
            _ => Store::Database(DatabaseStore::new(config.table)),
        };
        Self {
            store,
            cache_enabled: config.cache,
            cache: RwLock::new(None),
            cache_generation: AtomicU64::new(0),
        }
    }

    /// Build on a database table, with caching on. The provider's
    /// `Settings::new` is the same thing from config.
    pub fn on_table(table: impl Into<String>) -> Self {
        Self {
            store: Store::Database(DatabaseStore::new(table)),
            cache_enabled: true,
            cache: RwLock::new(None),
            cache_generation: AtomicU64::new(0),
        }
    }

    /// Build on an in-memory store, with caching on. Nothing persists.
    pub fn in_memory() -> Self {
        Self {
            store: Store::Memory(MemoryStore::new()),
            cache_enabled: true,
            cache: RwLock::new(None),
            cache_generation: AtomicU64::new(0),
        }
    }

    /// The stored value for `key`, decoded as `T`, or `None` when the key
    /// was never set.
    ///
    /// # Errors
    ///
    /// Fails on an invalid key, on a database error, or when the stored
    /// value isn't a `T`.
    pub async fn get<T: DeserializeOwned>(&self, key: &str) -> laravel::Result<Option<T>> {
        let value = self.get_raw(key).await?;
        match value {
            None => Ok(None),
            Some(value) => serde_json::from_value(value).map(Some).map_err(|_| {
                laravel::Error::msg(format!(
                    "setting `{key}` isn't a {}",
                    std::any::type_name::<T>()
                ))
            }),
        }
    }

    /// The stored value for `key`, decoded as `T`, or `default` when the
    /// key was never set.
    pub async fn get_or<T: DeserializeOwned>(&self, key: &str, default: T) -> laravel::Result<T> {
        Ok(self.get::<T>(key).await?.unwrap_or(default))
    }

    /// The stored value for `key` as raw JSON, or `None`.
    pub async fn get_raw(&self, key: &str) -> laravel::Result<Option<Value>> {
        validate_key(key)?;
        if self.cache_enabled {
            let guard = self.cache.read().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = guard.as_ref() {
                return Ok(cached.get(key).cloned());
            }
        }
        let value = self.store.get(key).await?;
        Ok(value)
    }

    /// Whether `key` has a stored value.
    pub async fn has(&self, key: &str) -> laravel::Result<bool> {
        Ok(self.get_raw(key).await?.is_some())
    }

    /// Store `value` under `key`, creating it when it doesn't exist yet.
    ///
    /// # Errors
    ///
    /// Fails on an invalid key, when `value` can't be serialized, or on
    /// a database error.
    pub async fn set<T: Serialize>(&self, key: &str, value: T) -> laravel::Result<()> {
        validate_key(key)?;
        let value = serde_json::to_value(value).map_err(|_| {
            laravel::Error::msg(format!("setting `{key}` can't be stored as JSON"))
        })?;
        self.store.set(key, &value).await?;
        if self.cache_enabled {
            self.cache_generation.fetch_add(1, Ordering::AcqRel);
            let mut cache = self.cache.write().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = cache.as_mut() {
                cached.insert(key.to_owned(), value);
            }
        }
        Ok(())
    }

    /// Store several settings at once.
    ///
    /// Each key is written individually (not one DB transaction). Prefer
    /// a single `set` when atomicity across keys matters.
    pub async fn set_many<T: Serialize>(
        &self,
        items: impl IntoIterator<Item = (&str, T)>,
    ) -> laravel::Result<()> {
        for (key, value) in items {
            self.set(key, value).await?;
        }
        Ok(())
    }

    /// Delete `key`. Returns whether anything was there.
    pub async fn forget(&self, key: &str) -> laravel::Result<bool> {
        validate_key(key)?;
        let removed = self.store.forget(key).await?;
        if self.cache_enabled {
            self.cache_generation.fetch_add(1, Ordering::AcqRel);
            let mut cache = self.cache.write().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = cache.as_mut() {
                cached.remove(key);
            }
        }
        Ok(removed)
    }

    /// Delete every key under `prefix`.
    ///
    /// `mail.` removes `mail.from` but not `mailbox`. A prefix without a
    /// trailing dot matches that exact key or `prefix.*` only — so
    /// `forget_with_prefix("mail")` does **not** delete `mailbox.host`.
    pub async fn forget_with_prefix(&self, prefix: &str) -> laravel::Result<usize> {
        validate_prefix(prefix)?;
        let keys: Vec<String> = self
            .all()
            .await?
            .keys()
            .filter(|key| key_matches_prefix(key, prefix))
            .cloned()
            .collect();
        let mut removed = 0;
        for key in keys {
            if self.forget(&key).await? {
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Every setting, as key → JSON value.
    ///
    /// With caching on, the first call loads the whole table and later
    /// calls read the cache until a write or [`clear_cache`](Self::clear_cache).
    pub async fn all(&self) -> laravel::Result<HashMap<String, Value>> {
        if self.cache_enabled {
            {
                let guard = self.cache.read().unwrap_or_else(|e| e.into_inner());
                if let Some(cached) = guard.as_ref() {
                    return Ok(cached.clone());
                }
            }
            let generation = self.cache_generation.load(Ordering::Acquire);
            let loaded = self.store.all().await?;
            let mut guard = self.cache.write().unwrap_or_else(|e| e.into_inner());
            // Drop the snapshot if a write landed while we were loading,
            // or if another task already filled a fresher cache.
            if guard.is_none()
                && self.cache_generation.load(Ordering::Acquire) == generation
            {
                *guard = Some(loaded.clone());
            }
            return Ok(guard.clone().unwrap_or(loaded));
        }
        self.store.all().await
    }

    /// Every setting under `prefix` (same matching rules as
    /// [`forget_with_prefix`](Self::forget_with_prefix)).
    pub async fn all_with_prefix(&self, prefix: &str) -> laravel::Result<HashMap<String, Value>> {
        validate_prefix(prefix)?;
        Ok(self
            .all()
            .await?
            .into_iter()
            .filter(|(key, _)| key_matches_prefix(key, prefix))
            .collect())
    }

    /// Drop the in-memory cache, so the next read loads the table again.
    pub fn clear_cache(&self) {
        self.cache_generation.fetch_add(1, Ordering::AcqRel);
        *self.cache.write().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Match `prefix.` as a literal prefix, or `prefix` as exact / `prefix.*`.
fn key_matches_prefix(key: &str, prefix: &str) -> bool {
    if prefix.is_empty() {
        return true;
    }
    if prefix.ends_with('.') {
        key.starts_with(prefix)
    } else {
        key == prefix || key.starts_with(&format!("{prefix}."))
    }
}

/// Check a settings key: a dotted path whose segments are letters,
/// digits, `_` or `-`, with no empty segments.
///
/// ```rust
/// use rupirate_settings::validate_key;
///
/// assert!(validate_key("site.name").is_ok());
/// assert!(validate_key("mail.from-address").is_ok());
/// assert!(validate_key("").is_err());
/// assert!(validate_key("site..name").is_err());
/// assert!(validate_key("site name").is_err());
/// ```
pub fn validate_key(key: &str) -> Result<(), SettingsError> {
    let valid = !key.is_empty()
        && key.split('.').all(|segment| {
            !segment.is_empty()
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        });
    if valid {
        Ok(())
    } else {
        Err(SettingsError::InvalidKey(key.to_owned()))
    }
}

/// Prefix rules match [`validate_key`], but a trailing `.` is allowed (`mail.`).
fn validate_prefix(prefix: &str) -> Result<(), SettingsError> {
    if prefix.is_empty() {
        return Err(SettingsError::InvalidPrefix(prefix.to_owned()));
    }
    let probe = if prefix.ends_with('.') {
        format!("{prefix}x")
    } else {
        prefix.to_owned()
    };
    validate_key(&probe).map_err(|_| SettingsError::InvalidPrefix(prefix.to_owned()))
}

// `SettingsError` converts to `laravel::Error` via the framework's blanket
// `From<E> where E: Into<anyhow::Error>` — do not add an explicit `From`
// (it conflicts with that blanket).

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_validated() {
        for key in ["site.name", "a", "mail.from-address", "x_y.z-1"] {
            assert!(validate_key(key).is_ok(), "{key}");
        }
        for key in [
            "",
            ".",
            "site.",
            ".site",
            "site..name",
            "site name",
            "site/name",
            "sité",
        ] {
            assert!(validate_key(key).is_err(), "{key}");
        }
    }

    #[tokio::test]
    async fn memory_store_round_trips_typed_values() {
        let settings = Settings::in_memory();
        settings.set("site.name", "Acme").await.unwrap();
        settings.set("site.users", 42).await.unwrap();
        settings.set("site.open", true).await.unwrap();
        settings.set("site.tags", vec!["a", "b"]).await.unwrap();

        assert_eq!(
            settings.get::<String>("site.name").await.unwrap(),
            Some("Acme".to_owned())
        );
        assert_eq!(settings.get::<i64>("site.users").await.unwrap(), Some(42));
        assert_eq!(settings.get::<bool>("site.open").await.unwrap(), Some(true));
        assert_eq!(
            settings.get::<Vec<String>>("site.tags").await.unwrap(),
            Some(vec!["a".to_owned(), "b".to_owned()])
        );
        assert_eq!(settings.get::<String>("missing").await.unwrap(), None);
        assert_eq!(
            settings
                .get_or("missing", "fallback".to_owned())
                .await
                .unwrap(),
            "fallback"
        );
    }

    #[tokio::test]
    async fn memory_store_wrong_type_is_an_error() {
        let settings = Settings::in_memory();
        settings.set("n", 7).await.unwrap();
        assert!(settings.get::<String>("n").await.is_err());
    }

    #[tokio::test]
    async fn memory_store_forget_and_prefix() {
        let settings = Settings::in_memory();
        settings.set("mail.from", "a@example.com").await.unwrap();
        settings.set("mail.host", "smtp").await.unwrap();
        settings.set("mailbox.host", "other").await.unwrap();
        settings.set("site.name", "Acme").await.unwrap();

        assert!(settings.has("mail.from").await.unwrap());
        assert!(settings.forget("mail.from").await.unwrap());
        assert!(!settings.forget("mail.from").await.unwrap());
        assert!(!settings.has("mail.from").await.unwrap());

        let mail = settings.all_with_prefix("mail.").await.unwrap();
        assert_eq!(mail.len(), 1);
        assert_eq!(settings.forget_with_prefix("mail.").await.unwrap(), 1);
        // `mail` without a trailing dot must not wipe `mailbox.*`.
        assert!(settings.has("mailbox.host").await.unwrap());
        assert_eq!(settings.forget_with_prefix("mail").await.unwrap(), 0);
        assert_eq!(settings.all().await.unwrap().len(), 2);
    }

    #[test]
    fn prefix_matching_does_not_cross_segment_boundaries() {
        assert!(key_matches_prefix("mail.from", "mail"));
        assert!(key_matches_prefix("mail.from", "mail."));
        assert!(!key_matches_prefix("mailbox.host", "mail"));
        assert!(!key_matches_prefix("mailbox.host", "mail."));
        assert!(key_matches_prefix("mail", "mail"));
    }

    #[tokio::test]
    async fn cache_is_kept_fresh_by_writes() {
        let settings = Settings::in_memory();
        settings.set("k", "v1").await.unwrap();
        assert_eq!(settings.all().await.unwrap().len(), 1);
        settings.set("k", "v2").await.unwrap();
        assert_eq!(
            settings.get::<String>("k").await.unwrap(),
            Some("v2".to_owned())
        );
        settings.clear_cache();
        assert_eq!(
            settings.get::<String>("k").await.unwrap(),
            Some("v2".to_owned())
        );
    }

    #[tokio::test]
    async fn invalid_keys_are_rejected() {
        let settings = Settings::in_memory();
        assert!(settings.set("bad key", 1).await.is_err());
        assert!(settings.get::<String>("bad key").await.is_err());
        assert!(settings.forget("bad key").await.is_err());
    }

    #[tokio::test]
    async fn empty_prefix_cannot_wipe_everything() {
        let settings = Settings::in_memory();
        settings.set("site.name", "Acme").await.unwrap();
        settings.set("mail.from", "a@test").await.unwrap();
        assert!(settings.forget_with_prefix("").await.is_err());
        assert!(settings.all_with_prefix("").await.is_err());
        assert_eq!(settings.all().await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn wrong_type_errors_do_not_echo_the_stored_value() {
        let settings = Settings::in_memory();
        let secret = "super-secret-token-9f3c";
        settings.set("auth.token", secret).await.unwrap();
        let err = settings
            .get::<i64>("auth.token")
            .await
            .expect_err("expected type mismatch");
        let message = err.to_string();
        assert!(!message.contains(secret));
        assert!(message.contains("auth.token"));
    }

    #[test]
    fn prefix_validation_allows_trailing_dot() {
        assert!(validate_prefix("mail.").is_ok());
        assert!(validate_prefix("mail").is_ok());
        assert!(validate_prefix("").is_err());
        assert!(validate_prefix("mail..").is_err());
    }
}
