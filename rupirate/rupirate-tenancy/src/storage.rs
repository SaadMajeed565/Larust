//! Tenant-scoped storage: files live under a per-tenant directory.
//!
//! While a tenant is current, every path is prefixed with
//! `{prefix}/{tenant}/` (`tenants/acme/invoices/1.pdf`) on the configured
//! disk, so tenants never see each other's files. Central requests (no
//! tenant) use the path unchanged.
//!
//! ```ignore
//! let storage = tenancy.storage();
//! storage.put("invoices/1.pdf", pdf_bytes).await?;
//! let bytes = storage.get("invoices/1.pdf").await?;
//! ```

use laravel::storage::{self, Contents};

use crate::Tenancy;

/// Storage scoped to the current tenant's directory.
pub struct TenantStorage {
    disk: String,
    prefix: String,
}

impl TenantStorage {
    pub fn new(disk: &str, prefix: &str) -> Self {
        Self {
            disk: disk.to_owned(),
            prefix: prefix.to_owned(),
        }
    }

    /// The path as stored: under the tenant's directory while one is current.
    pub fn path(&self, path: &str) -> String {
        match Tenancy::current_id() {
            Some(id) => format!("{}/{}/{}", self.prefix, id, path.trim_start_matches('/')),
            None => path.to_owned(),
        }
    }

    /// Write a file.
    pub async fn put(&self, path: &str, contents: impl Contents) -> laravel::Result<()> {
        storage::disk(&self.disk)?.put(&self.path(path), contents).await
    }

    /// Read a file's bytes.
    pub async fn get(&self, path: &str) -> laravel::Result<Vec<u8>> {
        Ok(storage::disk(&self.disk)?
            .get(&self.path(path))
            .await?
            .to_vec())
    }

    /// Whether a file exists.
    pub async fn exists(&self, path: &str) -> laravel::Result<bool> {
        storage::disk(&self.disk)?.exists(&self.path(path)).await
    }

    /// Delete a file (missing files delete without error).
    pub async fn delete(&self, path: &str) -> laravel::Result<()> {
        storage::disk(&self.disk)?.delete(&self.path(path)).await
    }

    /// Delete a tenant's whole directory, with everything in it.
    pub async fn delete_tenant_directory(&self, tenant_id: &str) -> laravel::Result<()> {
        storage::disk(&self.disk)?
            .delete_directory(&format!("{}/{}", self.prefix, tenant_id))
            .await
    }
}
