use laravel::config::Section;
use laravel::console::Console;
use laravel::container::Inject;

use crate::config::ScoutConfig;
use crate::scout::Scout;

/// Remove every document from one index.
#[laravel::console::command("scout:flush")]
pub async fn flush(
    /// The index to empty.
    index: String,
    console: &mut Console,
    scout: Inject<Scout>,
) -> laravel::Result<()> {
    scout.flush(&index).await?;
    console.line(format!(
        "Flushed the `{index}` index on the {} engine.",
        scout.driver()
    ));
    Ok(())
}

/// Report which engine the scout service uses and how it is configured.
/// Secrets are never printed — only whether they are set.
#[laravel::console::command("scout:status")]
pub async fn status(
    console: &mut Console,
    scout: Inject<Scout>,
    config: Section<ScoutConfig>,
) -> laravel::Result<()> {
    console.line(format!("Driver: {}", scout.driver()));
    console.line(format!("Prefix: {}", scout.prefix()));
    match scout.driver() {
        "meilisearch" => {
            console.line(format!("Host: {}", config.meilisearch_host));
            console.line(format!("Key set: {}", !config.meilisearch_key.is_empty()));
        }
        "algolia" => {
            console.line(format!("App ID: {}", config.algolia_app_id));
            console.line(format!("Key set: {}", !config.algolia_api_key.is_empty()));
        }
        "typesense" => {
            console.line(format!(
                "Host: {}://{}:{}",
                config.typesense_protocol, config.typesense_host, config.typesense_port
            ));
            console.line(format!("Key set: {}", !config.typesense_api_key.is_empty()));
        }
        _ => {
            console.line("In-memory collection engine: nothing to connect to.");
        }
    }
    Ok(())
}
