//! The `sanctum:` console commands.

use laravel::console::{clap, Console};
use laravel::container::Inject;

use crate::Sanctum;

/// Delete expired personal access tokens.
///
/// By default only tokens that expired more than 24 hours ago are
/// deleted (upstream Laravel's `--hours=24`): a token that expired
/// minutes ago is kept, so a client that presents it still gets a
/// clear "expired" answer instead of "unknown token", and an
/// operator can still see it in the audit log. Pass `--hours 0` to
/// delete every expired token. When `SANCTUM_EXPIRATION` is set,
/// tokens created more than `expiration + hours` ago are deleted
/// too, even when they have no expiry of their own.
///
/// ```console
/// $ cargo run -- sanctum:prune-expired --hours 48
/// Pruned 3 token(s) expired for more than 48 hour(s).
/// ```
#[derive(clap::Parser)]
#[command(
    name = "sanctum:prune-expired",
    about = "Delete expired personal access tokens"
)]
pub struct PruneExpired {
    /// Delete only tokens that expired more than this many hours
    /// ago (upstream default: 24).
    #[arg(long, default_value_t = 24)]
    pub hours: u64,
}

#[laravel::console::command]
impl PruneExpired {
    async fn handle(self, console: &mut Console, sanctum: Inject<Sanctum>) -> laravel::Result<()> {
        let pruned = sanctum.prune_expired_older_than(self.hours).await?;
        console.info(format!(
            "Pruned {pruned} token(s) expired for more than {} hour(s).",
            self.hours
        ));
        Ok(())
    }
}
