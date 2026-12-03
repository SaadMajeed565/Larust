use laravel::console::Console;
use laravel::container::Inject;

use crate::backup::Backup;

/// Run a backup now.
#[laravel::console::command("backup:run")]
pub async fn run_backup(console: &mut Console, backup: Inject<Backup>) -> laravel::Result<()> {
    let result = backup.run()?;
    console.line(&format!(
        "Backup complete: {} ({} files, {} bytes).",
        result.path.display(),
        result.files,
        result.size_bytes
    ));
    Ok(())
}

/// Delete backups older than the configured retention.
#[laravel::console::command("backup:clean")]
pub async fn clean_backups(console: &mut Console, backup: Inject<Backup>) -> laravel::Result<()> {
    let removed = backup.clean()?;
    console.line(&format!(
        "Deleted {removed} old backups (older than {} days).",
        backup.keep_days()
    ));
    Ok(())
}

/// List existing backups.
#[laravel::console::command("backup:list")]
pub async fn list_backups(console: &mut Console, backup: Inject<Backup>) -> laravel::Result<()> {
    let backups = backup.list();
    if backups.is_empty() {
        console.line("No backups found.");
    }
    for b in backups {
        console.line(&format!("{} ({} bytes)", b.path.display(), b.size_bytes));
    }
    Ok(())
}
