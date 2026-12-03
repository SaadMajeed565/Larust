use laravel::console::Console;
use laravel::container::Inject;

use crate::sitemap::Sitemap;

/// Generate the sitemap XML file.
#[laravel::console::command("sitemap:generate")]
pub async fn generate(
    /// Output path. Defaults to the configured path.
    #[arg(long)]
    output: Option<String>,
    /// Crawl the site first, then generate from the pages found.
    #[arg(long)]
    crawl: bool,
    console: &mut Console,
    sitemap: Inject<Sitemap>,
) -> laravel::Result<()> {
    if crawl {
        let max = sitemap.crawl_max_pages();
        let report = crate::crawler::crawl(&sitemap, max)
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        console.line(&format!(
            "Crawled {} page(s), found {} URL(s).",
            report.visited, report.found
        ));
    }
    let path = sitemap
        .save(output.as_deref())
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    console.success(&format!(
        "Sitemap written to {} ({} URL(s))",
        path.display(),
        sitemap.len()
    ));
    Ok(())
}
