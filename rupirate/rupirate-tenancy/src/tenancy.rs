//! The `Tenancy` service: tenant records, connection switching, and the
//! current tenant.
//!
//! Tenants live in the central database's `tenants` table. Each tenant
//! gets a runtime database connection named `{prefix}{id}` (registered
//! once, via the framework's `DatabaseManager`), and the current tenant
//! travels in the request context (`tenant`), which queued jobs and
//! workflows inherit from the code that dispatched them.
//!
//! The service never holds the current tenant in a field: a singleton's
//! fields must never hold per-request data. The context value is the
//! single source of truth; [`Tenancy::current`] loads the record from it.

use std::collections::HashSet;
use std::future::Future;
use std::sync::RwLock;

use laravel::config::database::ConnectionConfig;
use laravel::context;
use laravel::db;
use laravel::model::create;

use crate::config::TenancyConfig;
use crate::models::Tenant;

/// The context key the current tenant id is stored under.
pub const TENANT_CONTEXT_KEY: &str = "tenant";

/// The tenancy service, registered as a singleton by the provider.
pub struct Tenancy {
    config: TenancyConfig,
    /// Connections already registered with the `DatabaseManager`, by name.
    /// `add_connection` replaces (and closes) an existing entry, so a
    /// tenant's connection is registered exactly once per process.
    registered: RwLock<HashSet<String>>,
}

impl Tenancy {
    pub fn new(config: TenancyConfig) -> Self {
        Self {
            config,
            registered: RwLock::new(HashSet::new()),
        }
    }

    /// The package's configuration.
    pub fn config(&self) -> &TenancyConfig {
        &self.config
    }

    /// The current tenant's id, from the request context, if any.
    pub fn current_id() -> Option<String> {
        context::get::<String>(TENANT_CONTEXT_KEY)
    }

    /// The current tenant's record, from the central database, if any.
    pub async fn current(&self) -> laravel::Result<Option<Tenant>> {
        match Self::current_id() {
            Some(id) => self.find(&id).await,
            None => Ok(None),
        }
    }

    /// The runtime connection name for a tenant (`tenant_acme`, ...).
    pub fn connection_name(&self, tenant: &Tenant) -> String {
        format!("{}{}", self.config.connection_prefix, tenant.id)
    }

    /// The database URL for a tenant: the stored value when it is already a
    /// URL, otherwise the configured template with `{tenant}` replaced.
    pub fn database_url(&self, tenant: &Tenant) -> String {
        if tenant.database.contains("://") {
            return tenant.database.clone();
        }
        if self.config.database_url_template.is_empty() {
            return tenant.database.clone();
        }
        self.config
            .database_url_template
            .replace("{tenant}", &tenant.id)
            .replace("{id}", &tenant.id)
    }

    /// The queue name for a tenant's jobs (`tenant-acme`, ...).
    pub fn queue_name(&self, tenant: &Tenant) -> String {
        format!("{}{}", self.config.queue_prefix, tenant.id)
    }

    /// Tenant-scoped cache, on the default store.
    pub fn cache(&self) -> crate::TenantCache {
        crate::TenantCache::new()
    }

    /// Tenant-scoped storage, on the configured disk.
    pub fn storage(&self) -> crate::TenantStorage {
        crate::TenantStorage::new(&self.config.storage_disk, &self.config.storage_prefix)
    }

    /// Find a tenant by id, on the central connection.
    pub async fn find(&self, id: &str) -> laravel::Result<Option<Tenant>> {
        let central = db::manager().default_connection_name();
        Ok(Tenant::query()
            .connection(central)
            .filter(Tenant::id.eq(id.to_owned()))
            .first()
            .await?)
    }

    /// Find a tenant by domain, on the central connection.
    pub async fn find_by_domain(&self, domain: &str) -> laravel::Result<Option<Tenant>> {
        let central = db::manager().default_connection_name();
        Ok(Tenant::query()
            .connection(central)
            .filter(Tenant::domain.eq(domain.to_owned()))
            .first()
            .await?)
    }

    /// Every tenant, on the central connection.
    pub async fn all(&self) -> laravel::Result<Vec<Tenant>> {
        let central = db::manager().default_connection_name();
        Ok(Tenant::query()
            .connection(central)
            .order_by(Tenant::id.asc())
            .get()
            .await?)
    }

    /// Create a tenant record on the central connection.
    pub async fn create(&self, id: &str, domain: &str, database: &str) -> laravel::Result<Tenant> {
        Ok(create!(Tenant {
            id: id.to_owned(),
            domain: domain.to_owned(),
            database: database.to_owned(),
        })
        .await?)
    }

    /// Make a tenant current for the rest of the request (or command):
    /// register its database connection if needed and store its id in the
    /// context. It does not switch the default connection — use
    /// [`Tenancy::run_as`] (or the `IdentifyTenant` middleware) for that.
    pub async fn initialize(&self, tenant: &Tenant) -> laravel::Result<()> {
        self.register_connection(tenant).await;
        context::add(TENANT_CONTEXT_KEY, tenant.id.clone());
        Ok(())
    }

    /// Register a tenant's database connection with the `DatabaseManager`,
    /// once per process. Registering is cheap — pools connect lazily — so
    /// the provider calls [`Tenancy::register_all`] at boot; a tenant whose
    /// connection is already registered is a no-op.
    pub async fn register_connection(&self, tenant: &Tenant) {
        let name = self.connection_name(tenant);
        let already = self
            .registered
            .read()
            .expect("the tenancy registry is not poisoned")
            .contains(&name);
        if !already {
            let url = self.database_url(tenant);
            db::manager().add_connection(name.clone(), ConnectionConfig::new(url));
            self.registered
                .write()
                .expect("the tenancy registry is not poisoned")
                .insert(name);
        }
    }

    /// Register every tenant's connection. Best effort: tenants whose
    /// connection can't be registered are skipped (the provider logs them),
    /// and a central database that isn't migrated yet fails the whole call
    /// — the provider treats that as "no tenants yet".
    pub async fn register_all(&self) -> laravel::Result<()> {
        for tenant in self.all().await? {
            self.register_connection(&tenant).await;
        }
        Ok(())
    }

    /// Run `future` as a tenant: initialize it, then swap the default
    /// connection to the tenant's database for the future (models and the
    /// query builder included).
    pub async fn run_as<F: Future>(&self, tenant: &Tenant, future: F) -> laravel::Result<F::Output> {
        self.initialize(tenant).await?;
        let name = self.connection_name(tenant);
        Ok(db::using_connection(name, future).await)
    }

    /// Stop being a tenant: remove its runtime connection and clear the
    /// context value. The tenant's database file (if any) is untouched.
    pub async fn forget(&self, tenant: &Tenant) -> laravel::Result<()> {
        let name = self.connection_name(tenant);
        db::manager().remove_connection(&name);
        self.registered
            .write()
            .expect("the tenancy registry is not poisoned")
            .remove(&name);
        context::forget(TENANT_CONTEXT_KEY);
        Ok(())
    }
}
