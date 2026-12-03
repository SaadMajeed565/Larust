use laravel::console::Console;
use laravel::container::Inject;

use crate::library::MediaLibrary;

/// Re-generate image conversions for every stored media file.
#[laravel::console::command("media:regenerate")]
pub async fn regenerate(
    console: &mut Console,
    library: Inject<MediaLibrary>,
) -> laravel::Result<()> {
    let count = library.regenerate_conversions().await?;
    console.line(format!("Regenerated {count} conversions."));
    Ok(())
}

/// Delete every media row and file.
#[laravel::console::command("media:clear")]
pub async fn clear(console: &mut Console, library: Inject<MediaLibrary>) -> laravel::Result<()> {
    let count = library.clear_all().await?;
    console.line(format!("Deleted {count} media files."));
    Ok(())
}
