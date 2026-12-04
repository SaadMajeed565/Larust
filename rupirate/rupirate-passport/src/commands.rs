//! The `passport:` console commands.

use laravel::console::clap;
use laravel::console::Console;
use laravel::container::Inject;

use crate::passport::{split_scopes, Passport};

/// Create an OAuth client. The secret is shown once, at creation —
/// and only when `--show-secret` is passed. Without it the secret is
/// not printed, because command output is captured by CI logs and
/// terminal scrollback (R-L3): a secret printed by default ends up
/// in a log. Pass `--show-secret` in an interactive terminal, store
/// the secret, and never commit it.
///
/// ```console
/// $ cargo run -- passport:client --name "My App" --redirect https://app.example/callback --show-secret
/// Client ID: 1
/// Client secret: AbCdEf...
/// ```
#[derive(clap::Parser)]
#[command(name = "passport:client", about = "Create an OAuth client")]
pub struct CreateClient {
    /// The client's name.
    #[arg(long)]
    pub name: String,
    /// A redirect URI the client may use. Repeat for more than one.
    #[arg(long)]
    pub redirect: Vec<String>,
    /// Create a personal access client.
    #[arg(long)]
    pub personal: bool,
    /// The user the client belongs to.
    #[arg(long)]
    pub user: Option<i64>,
    /// Print the client secret. Without it the secret is not shown.
    #[arg(long)]
    pub show_secret: bool,
}

#[laravel::console::command]
impl CreateClient {
    async fn handle(
        self,
        console: &mut Console,
        passport: Inject<Passport>,
    ) -> laravel::Result<()> {
        let (client, secret) = passport
            .create_client(&self.name, self.user, &self.redirect, self.personal)
            .await?;
        console.line(format!("Client ID: {}", client.id));
        if client.is_confidential() {
            if self.show_secret {
                console.line(format!("Client secret: {secret}"));
            } else {
                console
                    .line("Client secret: hidden (pass --show-secret to display it at creation)");
            }
        }
        Ok(())
    }
}

/// Create a personal access token for a user, from a personal access
/// client. The token is shown once, at creation — and only when
/// `--show-token` is passed (R-L3: command output is captured by CI
/// logs). Pass `--show-token` in an interactive terminal and store
/// the token; it cannot be shown again.
///
/// ```console
/// $ cargo run -- passport:token --user 1 --client 1 --name api --scope "read write" --show-token
/// Token: AbCdEf...
/// ```
#[derive(clap::Parser)]
#[command(name = "passport:token", about = "Create a personal access token")]
pub struct CreateToken {
    /// The user the token acts for.
    #[arg(long)]
    pub user: i64,
    /// The personal access client to issue from.
    #[arg(long)]
    pub client: i64,
    /// The token's name.
    #[arg(long)]
    pub name: String,
    /// The scopes, space-delimited.
    #[arg(long)]
    pub scope: Option<String>,
    /// Print the token. Without it the token is not shown.
    #[arg(long)]
    pub show_token: bool,
}

#[laravel::console::command]
impl CreateToken {
    async fn handle(
        self,
        console: &mut Console,
        passport: Inject<Passport>,
    ) -> laravel::Result<()> {
        let scopes = self.scope.as_deref().map(split_scopes).unwrap_or_default();
        let pair = passport
            .personal_access_token(self.user, self.client, &self.name, &scopes)
            .await
            .map_err(|error| laravel::Error::msg(error.to_string()))?;
        if self.show_token {
            console.line(format!("Token: {}", pair.access_token));
        } else {
            console.line("Token: hidden (pass --show-token to display it at creation)");
        }
        Ok(())
    }
}

/// Delete expired auth codes and expired or revoked tokens.
#[laravel::console::command("passport:purge")]
pub async fn purge(console: &mut Console, passport: Inject<Passport>) -> laravel::Result<()> {
    let removed = passport.purge_expired().await?;
    console.line(format!("Purged {removed} expired or revoked rows."));
    Ok(())
}

/// Print the most recent audit events (step 13).
#[laravel::console::command("passport:audit")]
pub async fn audit(console: &mut Console, passport: Inject<Passport>) -> laravel::Result<()> {
    let events = passport
        .list_audit_events(crate::passport::AuditFilter::default(), 20)
        .await?;
    if events.is_empty() {
        console.line("No audit events recorded yet.");
        return Ok(());
    }
    for event in events {
        console.line(format!(
            "{} {} client={:?} user={:?}",
            event.occurred_at, event.event, event.client_id, event.user_id
        ));
    }
    Ok(())
}
