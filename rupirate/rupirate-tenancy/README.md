# rupirate-tenancy

Multi-tenancy for Laravel Rust, in the spirit of
[stancl/tenancy](https://github.com/stancl/tenancy) for Laravel PHP.

Tenants live in the central database's `tenants` table. Each tenant gets a
runtime database connection (`tenant_<id>`), identified by domain,
subdomain, or header through the `IdentifyTenant` middleware. Cache keys,
storage paths, and queue names scope to the tenant, so tenants never read
each other's data.

## Install

```toml
[dependencies]
rupirate-tenancy = { path = "../rupirate/rupirate-tenancy" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_tenancy::TenancyServiceProvider);
})
```

Run the app's migrations once — the provider registers the `tenants`
table migration, so `laravel migrate` creates it on the central database.

## Usage

Create a tenant:

```bash
laravel tenants:create acme acme.example.com --database=postgres://localhost/acme
laravel tenants:list
laravel tenants:delete acme
laravel tenants:migrate              # run the app's migrations on every tenant database
laravel tenants:migrate --tenant=acme --dry-run
```

The `database` value is the tenant database's connection URL. When it
holds no `://`, the `TENANCY_DATABASE_URL_TEMPLATE` builds the URL from
it (`sqlite:///data/{tenant}.db`, for example). SQLite file URLs need
`?mode=rwc` (or a pre-existing file) — sqlx does not create the file.

Identify tenants on the routes that serve them:

```rust
use rupirate_tenancy::IdentifyTenant;

route.middleware(IdentifyTenant).group(|route| {
    route.get("/dashboard", dashboard::show);
});
```

While a tenant is current, every model query and `db::table` call runs
on the tenant's database. Requests with no matching tenant run on as
central requests, so central routes (marketing pages, tenant signup)
keep working. The `header` strategy is the exception: a header naming
an unknown tenant is a `404`.

Work as a tenant outside a request (commands, jobs, tests):

```rust
let tenancy = app.resolve::<Tenancy>().await;
let tenant = tenancy.find("acme").await?.unwrap();
tenancy.run_as(&tenant, async {
    // models and db::table use the tenant's database here
}).await?;
```

Tenant-scoped cache and storage:

```rust
let cache = tenancy.cache();
cache.put("dashboard", &report, 10.minutes()).await?;
// stored as tenant:acme:dashboard on the default store

let storage = tenancy.storage();
storage.put("invoices/1.pdf", pdf_bytes).await?;
// stored as tenants/acme/invoices/1.pdf on the configured disk
```

Per-tenant queues: dispatch while a tenant is current and the job's
context carries the tenant id; name the queue with
`tenancy.queue_name(&tenant)` (`tenant-acme` by default).

## Configuration

| Setting | Env | Default |
| --- | --- | --- |
| Identification strategy (`domain`, `subdomain`, `header`) | `TENANCY_IDENTIFICATION` | `domain` |
| Header holding the tenant id | `TENANCY_HEADER` | `X-Tenant` |
| Runtime connection prefix | `TENANCY_CONNECTION_PREFIX` | `tenant_` |
| URL template for non-URL database values | `TENANCY_DATABASE_URL_TEMPLATE` | _(empty)_ |
| Cache key prefix | `TENANCY_CACHE_PREFIX` | `tenant` |
| Storage disk | `TENANCY_STORAGE_DISK` | `local` |
| Storage directory prefix | `TENANCY_STORAGE_PREFIX` | `tenants` |
| Queue name prefix | `TENANCY_QUEUE_PREFIX` | `tenant-` |

## How it works

- The provider registers the `Tenancy` singleton, the `tenants:*`
  commands, and the `tenants` table migration. At boot it pre-registers
  every tenant's database connection (best effort — a central database
  that isn't migrated yet just means tenants register lazily on first
  use).
- `Tenancy::initialize` registers the connection once per process and
  stores the tenant id in the request context (`tenant`), which queued
  jobs and workflows inherit. Central lookups always query the default
  connection explicitly, so they work even inside `run_as`.
- `tenants:migrate` runs the app's migrations per tenant in a fresh
  process of the app binary (`migrate --database=tenant_<id> --force`),
  because the framework runs migrations on one named connection at a
  time.
- No queue driver changes: queue scoping is by queue name, and the
  framework already propagates context values into dispatched jobs.

## Limitations

- The framework (0.1.4) has no `Artisan::call` equivalent and does not
  expose its `Migrator` to packages, so `tenants:migrate` re-invokes the
  app binary instead of running migrations in-process.
- Tenant databases are registered at runtime from the `tenants` table;
  a connection only exists once a tenant is known (boot pre-registration
  or first use). Code that names a tenant connection before any tenant
  exists will fail until the tenant is created.
- Cache scoping is by key prefix (the framework has no cache tags in
  0.1.4); there is no single call that flushes one tenant's keys.
