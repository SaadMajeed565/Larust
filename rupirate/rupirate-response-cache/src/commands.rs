use laravel::console::Console;
use laravel::container::Inject;

use crate::response_cache::ResponseCache;

/// Clear the whole response cache.
#[laravel::console::command("response-cache:clear")]
pub async fn clear(
    console: &mut Console,
    cache: Inject<ResponseCache>,
) -> laravel::Result<()> {
    cache.flush().await?;
    console.success("Response cache cleared.");
    Ok(())
}

/// Forget the cached response for one URL.
#[laravel::console::command("response-cache:forget")]
pub async fn forget(
    /// The full URL whose cached response to forget.
    url: String,
    console: &mut Console,
    cache: Inject<ResponseCache>,
) -> laravel::Result<()> {
    // The key format is prefix:method:url; forget by rebuilding the GET key.
    let key = cache.key_for_url("GET", &url);
    if cache.forget(&key).await? {
        console.success(&format!("Forgot cached response for {url}"));
    } else {
        console.line(&format!("No cached response for {url}"));
    }
    Ok(())
}
