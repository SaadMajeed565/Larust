use laravel::console::Console;
use laravel::container::Inject;

use crate::Sanctum;

/// Delete every expired personal access token.
#[laravel::console::command("sanctum:prune-expired")]
pub async fn prune_expired(console: &mut Console, sanctum: Inject<Sanctum>) -> laravel::Result<()> {
    let pruned = sanctum.prune_expired().await?;
    console.info(format!("Pruned {pruned} expired token(s)."));
    Ok(())
}
