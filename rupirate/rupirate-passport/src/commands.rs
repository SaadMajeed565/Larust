//! The `passport:` console commands.

use laravel::console::clap;
use laravel::console::Console;
use laravel::container::Inject;

use crate::passport::{split_scopes, Passport};

/// Create an OAuth client. The secret is printed once — store it, it
/// can't be shown again.
///
/// ```console
/// $ cargo run -- passport:client --name "My App" --redirect https://app.example/callback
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
            console.line(format!("Client secret: {secret}"));
        }
        Ok(())
    }
}

/// Create a personal access token for a user, from a personal access
/// client.
///
/// ```console
/// $ cargo run -- passport:token --user 1 --client 1 --name api --scope "read write"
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
        console.line(format!("Token: {}", pair.access_token));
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
