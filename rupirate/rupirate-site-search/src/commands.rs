use laravel::console::Console;
use laravel::container::Inject;

use crate::search::SiteSearch;

/// Show how many documents the index holds.
#[laravel::console::command("site-search:stats")]
pub async fn stats(
    console: &mut Console,
    search: Inject<SiteSearch>,
) -> laravel::Result<()> {
    console.line(&format!("{} document(s) indexed.", search.len()));
    Ok(())
}

/// Clear the whole index.
#[laravel::console::command("site-search:clear")]
pub async fn clear(
    console: &mut Console,
    search: Inject<SiteSearch>,
) -> laravel::Result<()> {
    search.clear();
    console.success("Site search index cleared.");
    Ok(())
}

/// Save the index to the configured file.
#[laravel::console::command("site-search:save")]
pub async fn save(
    console: &mut Console,
    search: Inject<SiteSearch>,
) -> laravel::Result<()> {
    let path = search.index_path().to_string();
    search
        .save_to_file(&path)
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    console.success(&format!("Index saved to {path}"));
    Ok(())
}

/// Load the index from the configured file.
#[laravel::console::command("site-search:load")]
pub async fn load(
    console: &mut Console,
    search: Inject<SiteSearch>,
) -> laravel::Result<()> {
    let path = search.index_path().to_string();
    search
        .load_from_file(&path)
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    console.success(&format!("Index loaded from {path} ({} documents)", search.len()));
    Ok(())
}
