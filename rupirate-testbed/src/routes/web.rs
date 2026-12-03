use laravel::auth::Authenticate;
use laravel::prelude::*;
use rupirate_honeypot::validate_honeypot;
use rupirate_response_cache::cache_response;
use rupirate_tenancy::IdentifyTenant;

use crate::http::handlers::{
    admin, api, auth, billing, blog, exports, misc, posts, uploads, welcome,
};

pub fn routes(route: &mut Router) {
    // Cacheable public pages only (rupirate-response-cache). The cache key
    // is method+URL with NO auth/cookie component, so caching the whole web
    // group leaked the authed dashboard to guests and served stale CSRF
    // tokens on forms. Forms and the signed-in area are outside this group.
    // Dump routes are NOT cached either (L6): /tools/dump-pg and
    // /tools/dump-mysql served stale cached 200s through the Postgres
    // outage, and a dump endpoint must always reflect the live database.
    route.middleware(cache_response).group(|route| {
        route.get("/", welcome::show);

        // Public blog.
        route.get("/blog", blog::index);
        route.get("/blog/{post:slug}", blog::show);

        // Public tools (small crates).
        route.get("/robots.txt", misc::robots);
        route.get("/tools", misc::tools);
        route.get("/tools/ssl", misc::ssl_check);
        route.get("/tools/ssl-local", misc::ssl_check_local);
        route.get("/tools/screenshot", misc::screenshot);
        route.get("/tools/pdf", misc::chrome_pdf);
        route.get("/tools/lighthouse", misc::lighthouse);

        // Exports (excel / ods / simple-excel / pdf-to-text).
        route.get("/exports/users.xlsx", exports::users_xlsx);
        route.get("/exports/users.csv", exports::users_csv);
        route.get("/exports/users.ods", exports::users_ods);
        route.get("/exports/simple.csv", exports::simple_csv);
        route.get("/exports/pdf-text", exports::pdf_text);
    });

    // Database dumps: never cached (see above).
    route.get("/tools/dump", misc::db_dump);
    route.get("/tools/dump-pg", misc::db_dump_pg);
    route.get("/tools/dump-mysql", misc::db_dump_mysql);

    // Forms (CSRF tokens must be fresh per session — never cached).
    route.get("/contact", misc::contact_form);
    route
        .post("/contact", misc::contact_store)
        .middleware(validate_honeypot);

    // Auth pages.
    route.get("/login", auth::login_form);
    route.post("/login", auth::login);
    route.get("/register", auth::register_form);
    route.post("/register", auth::register);
    route.post("/logout", auth::logout);

    // Framework social login (mock driver): /login/{provider}/redirect ->
    // mock OAuth server -> /login/{provider}/callback. The socialite
    // package's own routes live at /auth/{provider}[/callback].
    route.get("/login/{provider}/redirect", auth::social_redirect);
    route.get("/login/{provider}/callback", auth::social_callback);

    // Tenant dashboard (IdentifyTenant middleware; header X-Tenant).
    route
        .get("/tenant", misc::tenant_dashboard)
        .middleware(IdentifyTenant);

    // Signed-in area (session guard).
    route.middleware(Authenticate).group(|route| {
        route.get("/dashboard", admin::dashboard);
        route.get("/admin/analytics", admin::analytics);
        route.get("/admin/settings", admin::settings_page);
        route.get("/admin/mailcoach", admin::mailcoach_lists);
        route.post("/tokens", api::create_token);
        route.get("/posts/create", posts::create_form);
        route.post("/posts", posts::store);
        route.put("/posts/{post}", posts::update);
        route.get("/billing/invoices", billing::invoices);
        route.get("/billing/invoices/{invoice}/pdf", billing::invoice_pdf);
        route.get("/billing/subscription", billing::subscription);
        route.post("/billing/checkout", billing::checkout);
        route.get("/uploads", uploads::index);
        route.get("/uploads/new", uploads::form);
        route.post("/uploads", uploads::store);
    });

    route.fallback(async || laravel::abort(404));
}
