//! Multi-tenancy for Laravel Rust, in the spirit of stancl/tenancy.
//!
//! Tenants live in the central database's `tenants` table. Each tenant
//! gets a runtime database connection (`tenant_<id>`), identified by
//! domain, subdomain, or header through the [`IdentifyTenant`]
//! middleware, and cache, storage, and queue names scope to the tenant
//! through [`TenantCache`], [`TenantStorage`], and
//! [`Tenancy::queue_name`].
//!
//! Install the provider, then identify tenants on the routes that serve
//! them:
//!
//! ```ignore
//! Application::configure().with_providers(|providers| {
//!     providers.add(rupirate_tenancy::TenancyServiceProvider);
//! })
//! ```
//!
//! ```ignore
//! route.middleware(IdentifyTenant).group(|route| {
//!     route.get("/dashboard", dashboard::show);
//! });
//! ```

pub mod cache;
pub mod commands;
pub mod config;
pub mod middleware;
pub mod models;
pub mod provider;
pub mod storage;
pub mod tenancy;

pub use cache::TenantCache;
pub use config::TenancyConfig;
pub use middleware::IdentifyTenant;
pub use models::Tenant;
pub use provider::TenancyServiceProvider;
pub use storage::TenantStorage;
pub use tenancy::{TENANT_CONTEXT_KEY, Tenancy};
