use laravel::db;
use laravel::http::{Middleware, Next, Request, Response};

use crate::Tenancy;
use crate::models::Tenant;

/// Identify the request's tenant and run the request as that tenant.
///
/// The strategy comes from the configuration (`domain` by default):
///
/// * `domain` — the request host matches a tenant's `domain`;
/// * `subdomain` — the host's first label is the tenant id
///   (`acme.example.com` → `acme`);
/// * `header` — the configured header (default `X-Tenant`) holds the id.
///
/// A request with no matching tenant runs on as a central request, so
/// central routes (marketing pages, tenant signup) keep working. The
/// `header` strategy is the exception: a header naming an unknown tenant
/// is a `404`, because the caller explicitly asked for a tenant.
///
/// Attach it to the routes that serve tenants, after the session
/// middleware when the app needs sessions:
///
/// ```ignore
/// route.middleware(IdentifyTenant).group(|route| {
///     route.get("/dashboard", dashboard::show);
/// });
/// ```
pub struct IdentifyTenant;

impl Middleware for IdentifyTenant {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let tenancy = laravel::resolve::<Tenancy>().await?;
        let tenant = identify(&tenancy, &request).await?;

        match tenant {
            Some(tenant) => {
                tenancy.initialize(&tenant).await?;
                let name = tenancy.connection_name(&tenant);
                Ok(db::using_connection(name, next.run(request)).await)
            }
            None => Ok(next.run(request).await),
        }
    }
}

/// Resolve the request's tenant, if any.
async fn identify(tenancy: &Tenancy, request: &Request) -> laravel::Result<Option<Tenant>> {
    match tenancy.config().identification.as_str() {
        "header" => {
            let Some(id) = request.header(tenancy.config().header.as_str()) else {
                return Ok(None);
            };
            match tenancy.find(id).await? {
                Some(tenant) => Ok(Some(tenant)),
                None => Err(laravel::abort(404)),
            }
        }
        "subdomain" => {
            let host = request.host();
            let Some(id) = host.split('.').next().filter(|label| !label.is_empty()) else {
                return Ok(None);
            };
            tenancy.find(id).await
        }
        _ => tenancy.find_by_domain(&request.host()).await,
    }
}
