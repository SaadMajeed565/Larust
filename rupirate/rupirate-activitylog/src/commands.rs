use laravel::console::Console;
use laravel::container::Inject;

use crate::logger::ActivityLogger;

/// Delete activity entries older than the configured retention.
#[laravel::console::command("activitylog:clean")]
pub async fn clean(console: &mut Console, logger: Inject<ActivityLogger>) -> laravel::Result<()> {
    let deleted = logger.clean().await?;
    console.line(&format!(
        "Deleted {deleted} activity entries older than {} days.",
        logger.retention_days()
    ));
    Ok(())
}
