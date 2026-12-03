use laravel::console::Console;
use laravel::container::Inject;

use crate::pdf::PdfRenderer;

/// Render a PDF from a URL or raw HTML and write it to a file.
#[laravel::console::command("pdf:make")]
pub async fn make_pdf(
    /// URL to render, or raw HTML when --html is passed.
    source: String,
    /// Treat `source` as raw HTML instead of a URL.
    #[arg(long)]
    html: bool,
    /// Output path. Defaults to `output.pdf` in the current directory.
    #[arg(long)]
    output: Option<String>,
    /// Paper size (A3, A4, A5, Legal, Letter, Tabloid).
    #[arg(long)]
    paper_size: Option<String>,
    /// Landscape orientation.
    #[arg(long)]
    landscape: bool,
    console: &mut Console,
    renderer: Inject<PdfRenderer>,
) -> laravel::Result<()> {
    let mut pdf = if html {
        renderer.html(source)
    } else {
        renderer.url(source)
    };
    if let Some(size) = paper_size {
        pdf = pdf.paper_size(size);
    }
    if landscape {
        pdf = pdf.landscape(true);
    }

    let unsupported = pdf.unsupported_options();
    if !unsupported.is_empty() {
        console.warn(&format!(
            "Note: the Chrome CLI cannot apply: {}. Rendering with Chrome defaults for those.",
            unsupported.join(", ")
        ));
    }

    let path = output.unwrap_or_else(|| "output.pdf".to_string());
    match pdf.save(&path).await {
        Ok(written) => {
            console.success(&format!("PDF written to {}", written.display()));
            Ok(())
        }
        Err(e) => Err(laravel::Error::msg(e.to_string())),
    }
}
