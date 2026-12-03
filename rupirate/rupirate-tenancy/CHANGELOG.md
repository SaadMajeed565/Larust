# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- `Tenancy` service: tenant records on the central `tenants` table,
  per-tenant runtime database connections (`tenant_<id>`), `run_as` for
  connection switching, `database_url` template support.
- `IdentifyTenant` middleware: `domain`, `subdomain`, and `header`
  identification; unmatched requests run on as central.
- `TenantCache` and `TenantStorage`: per-tenant cache-key and storage-path
  prefixes; per-tenant queue names via `Tenancy::queue_name`.
- Commands: `tenants:list`, `tenants:create`, `tenants:delete`,
  `tenants:migrate` (per-tenant, via re-invoking the app binary).
- `tenants` table migration, registered by the provider.
