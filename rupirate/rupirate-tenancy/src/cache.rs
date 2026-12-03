//! Tenant-scoped cache: the same keys, prefixed per tenant.
//!
//! The framework's cache has no tenant concept, so this wrapper prefixes
//! every key with `{prefix}:{tenant}:` while a tenant is current
//! (`tenant:acme:dashboard`). Central requests (no tenant) use the key
//! unchanged. Two tenants can therefore share one cache store without
//! ever reading each other's values.
//!
//! ```ignore
//! let cache = TenantCache::new();
//! cache.put("dashboard", &report, 10.minutes()).await?;
//! let report: Option<Report> = cache.get("dashboard").await?;
//! ```

use laravel::cache;
use laravel::time::ZonedDateTimeArithmetic;
use serde::{Deserialize, Serialize};

use crate::Tenancy;

/// A cache that scopes its keys to the current tenant.
pub struct TenantCache;

impl TenantCache {
    pub fn new() -> Self {
        Self
    }

    /// The key as stored: prefixed while a tenant is current.
    pub fn key(&self, key: &str) -> String {
        match Tenancy::current_id() {
            Some(id) => format!("tenant:{id}:{key}"),
            None => key.to_owned(),
        }
    }

    /// Read a value, or `None` on a miss.
    pub async fn get<T: for<'de> Deserialize<'de>>(&self, key: &str) -> laravel::Result<Option<T>> {
        cache::get(&self.key(key)).await
    }

    /// Store a value with a time-to-live, e.g. `10.minutes()`.
    pub async fn put<T: Serialize + Send + Sync>(
        &self,
        key: &str,
        value: &T,
        ttl: impl Into<ZonedDateTimeArithmetic>,
    ) -> laravel::Result<()> {
        cache::put(&self.key(key), value, ttl).await
    }

    /// Whether a key exists.
    pub async fn has(&self, key: &str) -> laravel::Result<bool> {
        cache::has(&self.key(key)).await
    }

    /// Remove a key.
    pub async fn forget(&self, key: &str) -> laravel::Result<()> {
        cache::forget(&self.key(key)).await?;
        Ok(())
    }
}

impl Default for TenantCache {
    fn default() -> Self {
        Self::new()
    }
}
