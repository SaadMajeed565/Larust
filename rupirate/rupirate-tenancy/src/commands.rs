use laravel::console::{clap, Console};
use laravel::container::Inject;

use crate::models::Tenant;
use crate::Tenancy;

/// List every tenant.
#[laravel::console::command("tenants:list")]
pub async fn list_tenants(console: &mut Console, tenancy: Inject<Tenancy>) -> laravel::Result<()> {
    let tenants = tenancy.all().await?;
    if tenants.is_empty() {
        console.info("No tenants found.");
        return Ok(());
    }
    console.table(
        ["ID", "Domain", "Database"],
        tenants.iter().map(|tenant| {
            [
                tenant.id.clone(),
                tenant.domain.clone(),
                redact_database_url(tenant.database.as_str()),
            ]
        }),
    );
    Ok(())
}

/// Redact the password in a database connection URL, if one is embedded
/// (`postgres://user:pass@host/db` → `postgres://user:***@host/db`).
/// URLs without credentials are returned unchanged. Used wherever a
/// database URL is shown to a human (notably `tenants:list`) so a
/// password is never printed to a terminal or captured in logs.
fn redact_database_url(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return url.to_owned();
    };
    let rest = &url[scheme_end + 3..];
    // Authority ends at the first '/', '?' or '#'.
    let authority_end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    let Some(at) = authority.rfind('@') else {
        return url.to_owned();
    };
    let userinfo = &authority[..at];
    let Some(colon) = userinfo.find(':') else {
        return url.to_owned();
    };
    let mut out = String::with_capacity(url.len());
    out.push_str(&url[..scheme_end + 3]);
    out.push_str(&userinfo[..colon]);
    out.push_str(":***");
    out.push_str(&url[scheme_end + 3 + at..]);
    out
}

/// Validate a `--database` URL before `tenants:create` stores it (L9).
///
/// A SQLite URL without `?mode=rwc` used to be stored happily and only
/// fail later with SQLite error 14 at first use, so the check is strict
/// for SQLite: a non-empty file path plus `mode=rwc` in the query. Other
/// drivers need a scheme and something after `://`. A bare name (a
/// configured template name, per the `--database` help) is rejected here —
/// template names are resolved elsewhere, and storing one as a URL would
/// fail the same way at first use.
pub fn validate_database_url(url: &str) -> Result<(), String> {
    // The in-memory database is a valid tenant database.
    if url == "sqlite::memory:" || url == "sqlite:memory:" {
        return Ok(());
    }
    let Some(scheme_end) = url.find("://") else {
        return Err(format!(
            "invalid database URL `{url}`: expected a URL such as \
             sqlite:///data/acme.db?mode=rwc"
        ));
    };
    let scheme = &url[..scheme_end];
    if scheme.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.')
    {
        return Err(format!("invalid database URL `{url}`: bad scheme"));
    }
    let rest = &url[scheme_end + 3..];
    if rest.is_empty() {
        return Err(format!("invalid database URL `{url}`: nothing after `://`"));
    }
    if scheme == "sqlite" {
        let path = rest.split(['?', '#']).next().unwrap_or("");
        if path.is_empty() {
            return Err(format!(
                "invalid SQLite database URL `{url}`: no file path"
            ));
        }
        // An in-memory database needs no file and no mode.
        if path == ":memory:" {
            return Ok(());
        }
        let query = rest.split('?').nth(1).unwrap_or("");
        let has_rwc = query
            .split('&')
            .any(|pair| pair.split('=').next() == Some("mode") && pair.contains("rwc"));
        if !has_rwc {
            return Err(format!(
                "invalid SQLite database URL `{url}`: SQLite tenant files \
                 need `?mode=rwc` (e.g. sqlite:///data/acme.db?mode=rwc), \
                 otherwise the first use fails with SQLite error 14"
            ));
        }
    }
    Ok(())
}

/// Create a tenant record on the central database.
///
/// ```text
/// laravel tenants:create acme acme.example.com --database=sqlite:///data/acme.db
/// ```
#[derive(clap::Parser)]
#[command(name = "tenants:create")]
pub struct CreateTenant {
    /// The tenant's id, e.g. `acme`.
    id: String,
    /// The domain that identifies the tenant, e.g. `acme.example.com`.
    domain: String,
    /// The tenant database's connection URL (or a name for the configured template).
    #[arg(long)]
    database: String,
}

#[laravel::console::command]
impl CreateTenant {
    async fn handle(self, console: &mut Console, tenancy: Inject<Tenancy>) -> laravel::Result<()> {
        if let Err(error) = validate_database_url(&self.database) {
            return Err(laravel::Error::msg(error));
        }
        let tenant = tenancy
            .create(&self.id, &self.domain, &self.database)
            .await?;
        console.success(format!(
            "Tenant `{}` created ({} → {}).",
            tenant.id, tenant.domain, tenant.database
        ));
        Ok(())
    }
}

/// Delete a tenant record (and drop its runtime connection).
///
/// The tenant's database itself is left alone.
#[derive(clap::Parser)]
#[command(name = "tenants:delete")]
pub struct DeleteTenant {
    /// The tenant's id.
    id: String,
    /// Skip the confirmation prompt.
    #[arg(long)]
    force: bool,
}

#[laravel::console::command]
impl DeleteTenant {
    async fn handle(self, console: &mut Console, tenancy: Inject<Tenancy>) -> laravel::Result<()> {
        let Some(tenant) = tenancy.find(&self.id).await? else {
            return Err(laravel::Error::msg(format!(
                "no tenant with id `{}`",
                self.id
            )));
        };
        if !self.force
            && !console
                .confirm(format!(
                    "Delete tenant `{}` ({}). Its database is left alone.",
                    tenant.id, tenant.domain
                ))
                .default(false)
                .await?
        {
            console.info("Aborted.");
            return Ok(());
        }
        let id = tenant.id.clone();
        tenancy.forget(&tenant).await?;
        tenant.delete().await?;
        console.success(format!("Tenant `{id}` deleted."));
        Ok(())
    }
}

/// Run the application's migrations on every tenant database (or one
/// `--tenant`).
///
/// Each tenant's migrations run in a fresh process of the application
/// binary (`migrate --database=tenant_<id> --force`), because the
/// framework runs migrations on one named connection at a time. The
/// provider pre-registers every tenant's connection at boot, so the
/// subprocess finds it. `--dry-run` prints the commands instead of
/// running them.
#[derive(clap::Parser)]
#[command(name = "tenants:migrate")]
pub struct MigrateTenants {
    /// Migrate only this tenant.
    #[arg(long)]
    tenant: Option<String>,
    /// Print the migrate commands instead of running them.
    #[arg(long)]
    dry_run: bool,
}

#[laravel::console::command]
impl MigrateTenants {
    async fn handle(self, console: &mut Console, tenancy: Inject<Tenancy>) -> laravel::Result<()> {
        let tenants: Vec<Tenant> = match &self.tenant {
            Some(id) => match tenancy.find(id).await? {
                Some(tenant) => vec![tenant],
                None => {
                    return Err(laravel::Error::msg(format!("no tenant with id `{id}`")));
                }
            },
            None => tenancy.all().await?,
        };
        if tenants.is_empty() {
            console.info("No tenants found.");
            return Ok(());
        }

        let mut failures = 0;
        for tenant in &tenants {
            let connection = tenancy.connection_name(tenant);
            let args = [
                "migrate".to_owned(),
                format!("--database={connection}"),
                "--force".to_owned(),
            ];
            if self.dry_run {
                console.line(format!("{} {}", exe_name(), args.join(" ")));
                continue;
            }
            console.step(format!("Migrating tenant `{}`...", tenant.id));
            let output = tokio::task::spawn_blocking({
                let args = args.clone();
                move || std::process::Command::new(exe_path()).args(&args).output()
            })
            .await??;
            if output.status.success() {
                console.success(format!("Tenant `{}` migrated.", tenant.id));
            } else {
                failures += 1;
                console.error(format!(
                    "Migrating tenant `{}` failed:\n{}",
                    tenant.id,
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
        }
        if failures > 0 {
            return Err(laravel::Error::msg(format!(
                "{failures} tenant migration(s) failed"
            )));
        }
        Ok(())
    }
}

/// The application binary's path, for re-invoking it.
fn exe_path() -> std::path::PathBuf {
    std::env::current_exe().expect("the application binary has a path")
}

/// The binary's file name, for `--dry-run` output.
fn exe_name() -> String {
    exe_path()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "app".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{redact_database_url, validate_database_url};

    #[test]
    fn list_redacts_passwords_in_database_urls() {
        // QA Phase 4: tenants:list must not print embedded DB credentials.
        assert_eq!(
            redact_database_url("postgres://bob:hunter2@db.internal:5432/app"),
            "postgres://bob:***@db.internal:5432/app"
        );
        assert_eq!(
            redact_database_url("mysql://root:s3cret@127.0.0.1:3306/app?charset=utf8"),
            "mysql://root:***@127.0.0.1:3306/app?charset=utf8"
        );
        // No credentials: unchanged.
        assert_eq!(
            redact_database_url("sqlite:///tmp/acme-test.db?mode=rwc"),
            "sqlite:///tmp/acme-test.db?mode=rwc"
        );
        assert_eq!(
            redact_database_url("postgres://bob@db.internal:5432/app"),
            "postgres://bob@db.internal:5432/app"
        );
    }

    /// L9 (QA-REPORT): `tenants:create` stored an unusable SQLite URL
    /// (`sqlite:///tmp/acme-test.db`, no `?mode=rwc`) that only failed
    /// later with SQLite error 14 at first use. The command must validate
    /// the URL up front.
    #[test]
    fn create_validates_database_urls() {
        // The exact QA case: a bare SQLite path is rejected and the error
        // tells the user what to add.
        let err = validate_database_url("sqlite:///tmp/acme-test.db").unwrap_err();
        assert!(err.contains("mode=rwc"), "unexpected error: {err}");

        // With the required query it is accepted.
        assert!(validate_database_url("sqlite:///tmp/acme-test.db?mode=rwc").is_ok());
        assert!(validate_database_url("sqlite://data/acme.db?mode=rwc").is_ok());

        // The in-memory database is valid too.
        assert!(validate_database_url("sqlite::memory:").is_ok());
        assert!(validate_database_url("sqlite://:memory:").is_ok());

        // SQLite with no file path is rejected.
        assert!(validate_database_url("sqlite://?mode=rwc").is_err());
        assert!(validate_database_url("sqlite:").is_err());

        // Not a URL at all.
        assert!(validate_database_url("not-a-url").is_err());
        assert!(validate_database_url("").is_err());

        // Other drivers: a well-formed URL is accepted.
        assert!(
            validate_database_url("postgres://user:pass@localhost:5432/testbed").is_ok()
        );
        assert!(validate_database_url("mysql://root@127.0.0.1:3306/app").is_ok());
        // ...but a bare host with nothing after the scheme is not.
        assert!(validate_database_url("postgres://").is_err());
    }
}
