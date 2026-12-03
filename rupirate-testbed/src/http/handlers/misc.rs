use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use laravel::http::Json;
use laravel::prelude::*;
use laravel::view::View;
use rupirate_browsershot::Browsershot;
use rupirate_calendar_links::Event;
use rupirate_db_dumper::{Dumper, MysqlDumper, PostgresDumper, SqliteDumper};
use rupirate_holidays::Holidays;
use rupirate_honeypot::Honeypot;
use rupirate_lighthouse::Lighthouse;
use rupirate_og_image::OgImage;
use rupirate_opening_hours::OpeningHours;
use rupirate_pdf::PdfRenderer;
use rupirate_ray::ray;
use rupirate_robots_txt::RobotsTxtBuilder;
use rupirate_ssl_certificate::SslCertificate;
use rupirate_temporary_directory::TemporaryDirectory;
use rupirate_tenancy::Tenancy;
use rupirate_url_signer::UrlSigner;
use serde_json::json;

/// GET /robots.txt — built with rupirate-robots-txt.
pub async fn robots() -> Response {
    let text = RobotsTxtBuilder::new()
        .group("*")
        .disallow("/admin")
        .disallow("/api")
        .allow("/blog")
        .crawl_delay(10.0)
        .done()
        .build();
    ([("content-type", "text/plain")], text).into_response()
}

/// GET /tools — a page of small-tool demos: calendar links, holidays,
/// opening hours, signed URLs, OG image, temp dirs, ray.
pub async fn tools() -> laravel::Result<View> {
    let event = Event::new("Rupirate Testbed launch")
        .start(DateTime::from_timestamp(1_800_000_000, 0).unwrap_or_default())
        .end(DateTime::from_timestamp(1_800_003_600, 0).unwrap_or_default())
        .description("Demo event")
        .location("The Internet");
    let google_link = event.google().unwrap_or_default();
    let ics = event.ics().unwrap_or_default();

    let today = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
    let christmas = Holidays::is_holiday("US", NaiveDate::from_ymd_opt(2026, 12, 25).unwrap());
    let us_holidays = Holidays::for_country("US", 2026).len();

    // NOTE: each day takes ONE range string via monday()/tuesday(); split days
    // need day(Weekday::Mon, &["09:00-12:00", "13:00-17:00"]) — a comma-joined
    // string ("09:00-12:00,13:00-17:00") is NOT accepted and fails with
    // `invalid time "12:00,13:00-17:00": expected HH:MM`.
    let hours = OpeningHours::builder()
        .day(chrono::Weekday::Mon, &["09:00-12:00", "13:00-17:00"])
        .map_err(|e| laravel::Error::msg(e.to_string()))?
        .day(chrono::Weekday::Tue, &["09:00-12:00", "13:00-17:00"])
        .map_err(|e| laravel::Error::msg(e.to_string()))?
        .build();
    let open_now = hours.is_open_at(NaiveDateTime::new(
        today,
        chrono::NaiveTime::from_hms_opt(10, 0, 0).unwrap(),
    ));

    let signer = UrlSigner::with_str_secret("testbed-secret-only");
    let expires = (Utc::now().timestamp() + 3600) as u64;
    let signed = signer.sign("https://example.com/download/report.pdf", expires);
    let verified = signer.verify(&signed).unwrap_or(0);

    let og_svg = OgImage::new()
        .title("Rupirate Testbed")
        .subtitle("All 55 packages, one app")
        .background("#1a1a2e")
        .map_err(|e| laravel::Error::msg(e.to_string()))?
        .to_svg();

    let tmp = TemporaryDirectory::with_prefix("testbed-").map_err(|e| laravel::Error::msg(e.to_string()))?;
    let tmp_path = tmp.path().to_path_buf();
    tmp.delete().map_err(|e| laravel::Error::msg(e.to_string()))?;

    // NOTE: ray() builds a reqwest BLOCKING client; calling it directly from
    // an async handler panics when the client is dropped ("Cannot drop a
    // runtime in a context where blocking is not allowed"). It must run on a
    // blocking thread. The mock Ray app (services/mock-ray.py) records the
    // POST to services/ray-captured.jsonl.
    let payload = json!({ "event": "tools page", "open_now": open_now });
    laravel::task::spawn_blocking(move || {
        ray().send(payload);
    })
    .await
    .map_err(|e| laravel::Error::msg(e.to_string()))?;

    Ok(view(
        "misc.tools",
        data! {
            google_link, ics, christmas, us_holidays, open_now,
            signed, verified, og_svg, tmp_path
        },
    ))
}

/// GET /contact — honeypot-protected form (rupirate-honeypot).
pub async fn contact_form(honeypot: Inject<Honeypot>) -> View {
    let fields = honeypot.render();
    view("misc.contact", data! { fields })
}

/// POST /contact — honeypot validation runs in middleware; a clean submit
/// just confirms.
pub async fn contact_store() -> Json<serde_json::Value> {
    Json(json!({ "ok": true, "message": "Thanks — message received." }))
}

/// GET /tools/dump — SQLite dump via rupirate-db-dumper (blocking).
pub async fn db_dump() -> laravel::Result<Json<serde_json::Value>> {
    let path = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "sqlite:database/database.sqlite".to_string())
        .trim_start_matches("sqlite:")
        .split('?')
        .next()
        .unwrap_or("database/database.sqlite")
        .to_string();
    let sql = laravel::task::spawn_blocking(move || SqliteDumper::new(std::path::PathBuf::from(path)).dump_to_string())
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(
        json!({ "bytes": sql.len(), "contains_users": sql.contains("CREATE TABLE") }),
    ))
}

/// GET /tools/dump-pg — Postgres dump via rupirate-db-dumper (blocking).
/// Test database `testbed_pg` on 127.0.0.1:5432, user `testbed` / fake password.
/// Requires pg_dump on PATH and the local PostgreSQL cluster running.
pub async fn db_dump_pg() -> laravel::Result<Json<serde_json::Value>> {
    let sql = laravel::task::spawn_blocking(|| {
        PostgresDumper::new("testbed_pg")
            .host("127.0.0.1")
            .port(5432)
            .username("testbed")
            .password("testbed")
            .dump_to_string()
    })
    .await
    .map_err(|e| laravel::Error::msg(e.to_string()))?
    .map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(
        json!({ "bytes": sql.len(), "contains_notes": sql.contains("notes") }),
    ))
}

/// GET /tools/dump-mysql — MySQL dump via rupirate-db-dumper (blocking).
/// Test database `testbed_mysql` on 127.0.0.1:3306, user `testbed` / fake password.
/// Requires mysqldump on PATH and the local MySQL server running.
pub async fn db_dump_mysql() -> laravel::Result<Json<serde_json::Value>> {
    let sql = laravel::task::spawn_blocking(|| {
        MysqlDumper::new("testbed_mysql")
            .host("127.0.0.1")
            .port(3306)
            .username("testbed")
            .password("testbed")
            .dump_to_string()
    })
    .await
    .map_err(|e| laravel::Error::msg(e.to_string()))?
    .map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(
        json!({ "bytes": sql.len(), "contains_notes": sql.contains("notes") }),
    ))
}

/// GET /tools/ssl — check the TLS certificate of a host (blocking network).
/// NOTE: live fetching is NOT TESTED in this environment — the proxy blocks
/// external TLS (example.com handshake fails), and the crate verifies strictly
/// against webpki roots, so a self-signed local cert cannot complete a
/// handshake either. See /tools/ssl-local for the parsing path.
pub async fn ssl_check() -> laravel::Result<Json<serde_json::Value>> {
    let cert = laravel::task::spawn_blocking(|| SslCertificate::for_host("example.com"))
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(json!({
        "valid": cert.is_valid(),
        "expired": cert.is_expired(),
        "days_until_expiry": cert.days_until_expiry(),
        "matches_example_com": cert.matches_domain("example.com"),
    })))
}

/// GET /tools/ssl-local — parse the testbed's own self-signed localhost cert
/// (DER fixture) with rupirate-ssl-certificate. Exercises Certificate parsing
/// (validity, expiry, domain match) over HTTP without a live handshake.
pub async fn ssl_check_local() -> laravel::Result<Json<serde_json::Value>> {
    let der = laravel::task::spawn_blocking(|| std::fs::read("services/localhost-cert.der"))
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    let cert = rupirate_ssl_certificate::Certificate::from_der(&der).map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(json!({
        "valid": cert.is_valid(),
        "expired": cert.is_expired(),
        "days_until_expiry": cert.days_until_expiry(),
        "matches_localhost": cert.matches_domain("localhost"),
        "matches_example_com": cert.matches_domain("example.com"),
    })))
}

/// GET /tools/screenshot — Browsershot screenshot of the blog (needs Chrome).
pub async fn screenshot() -> laravel::Result<Json<serde_json::Value>> {
    let out = std::env::temp_dir().join("testbed-screenshot.png");
    let result = laravel::task::spawn_blocking(move || Browsershot::url("http://127.0.0.1:8000/blog").screenshot(&out))
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    match result {
        Ok(path) => Ok(Json(json!({ "ok": true, "path": path.to_string_lossy() }))),
        Err(e) => Ok(Json(json!({ "ok": false, "error": e.to_string() }))),
    }
}

/// GET /tools/pdf — Chrome PDF of the blog (rupirate-pdf, needs Chrome).
pub async fn chrome_pdf(renderer: Inject<PdfRenderer>) -> laravel::Result<Json<serde_json::Value>> {
    match renderer
        .url("http://127.0.0.1:8000/blog")
        .paper_size("A4")
        .bytes()
        .await
    {
        Ok(bytes) => Ok(Json(json!({ "ok": true, "bytes": bytes.len() }))),
        Err(e) => Ok(Json(json!({ "ok": false, "error": e.to_string() }))),
    }
}

/// GET /tools/lighthouse — Lighthouse audit of the blog (needs Chrome).
pub async fn lighthouse() -> laravel::Result<Json<serde_json::Value>> {
    let result = laravel::task::spawn_blocking(|| Lighthouse::new().url("http://127.0.0.1:8000/blog").run())
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    match result {
        Ok(report) => Ok(Json(json!({
            "ok": true,
            "passes_90": report.passes(90.0),
            "scores": report.scores_percent().iter().map(|(k, v)| (k.to_string(), *v)).collect::<Vec<_>>(),
        }))),
        Err(e) => Ok(Json(json!({ "ok": false, "error": e.to_string() }))),
    }
}

/// GET /tenant — current tenant dashboard (IdentifyTenant middleware).
pub async fn tenant_dashboard(tenancy: Inject<Tenancy>) -> laravel::Result<View> {
    let tenant = tenancy.current().await?;
    let name = tenant
        .as_ref()
        .map(|t| t.id.clone())
        .unwrap_or_else(|| "no tenant".to_string());
    Ok(view("misc.tenant", data! { name }))
}
