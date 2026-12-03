use laravel::config::Section;

/// Configuration for the tenancy package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Debug, Section)]
pub struct TenancyConfig {
    /// How a request's tenant is identified: `domain` (the request host
    /// matches a tenant's domain), `subdomain` (the host's first label is
    /// the tenant id), or `header` (the `X-Tenant` header holds the id).
    #[env("TENANCY_IDENTIFICATION", default = "domain")]
    pub identification: String,

    /// The header that holds the tenant id when `identification` is `header`.
    #[env("TENANCY_HEADER", default = "X-Tenant")]
    pub header: String,

    /// Prefix for the runtime database connection each tenant gets
    /// (`tenant_acme`, ...).
    #[env("TENANCY_CONNECTION_PREFIX", default = "tenant_")]
    pub connection_prefix: String,

    /// Template for building a tenant's database URL from its stored
    /// `database` value when that value is not already a URL (no `://`).
    /// `{tenant}` is replaced with the tenant id. Empty means the stored
    /// value is always used as-is.
    #[env("TENANCY_DATABASE_URL_TEMPLATE", default = "")]
    pub database_url_template: String,

    /// Prefix applied to cache keys while a tenant is active, so tenants
    /// never read each other's cached values.
    #[env("TENANCY_CACHE_PREFIX", default = "tenant")]
    pub cache_prefix: String,

    /// The storage disk tenant files live on.
    #[env("TENANCY_STORAGE_DISK", default = "local")]
    pub storage_disk: String,

    /// The directory on that disk tenant files live under.
    #[env("TENANCY_STORAGE_PREFIX", default = "tenants")]
    pub storage_prefix: String,

    /// Prefix for per-tenant queue names (jobs dispatched while a tenant is
    /// active go to `{prefix}{tenant}` unless the dispatch names a queue).
    #[env("TENANCY_QUEUE_PREFIX", default = "tenant-")]
    pub queue_prefix: String,
}
