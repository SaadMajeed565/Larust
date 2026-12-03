use laravel::console::Console;
use laravel::container::Inject;

use crate::og_image::OgImage;

/// Generate an Open Graph image and write it to a file.
#[laravel::console::command("og-image:generate")]
pub async fn generate(
    /// The title text drawn on the image.
    title: String,
    /// Optional subtitle drawn under the title.
    #[arg(long)]
    subtitle: Option<String>,
    /// Output path. Defaults to `og-image.png` in the current directory.
    #[arg(long)]
    output: Option<String>,
    /// Background color as #rrggbb.
    #[arg(long)]
    background: Option<String>,
    /// Render SVG instead of PNG.
    #[arg(long)]
    svg: bool,
    console: &mut Console,
    og: Inject<OgImage>,
) -> laravel::Result<()> {
    let mut image = (*og).clone().title(title);
    if let Some(subtitle) = subtitle {
        image = image.subtitle(subtitle);
    }
    if let Some(background) = background {
        image = image
            .background(&background)
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
    }

    let path = if svg {
        output.unwrap_or_else(|| "og-image.svg".to_string())
    } else {
        output.unwrap_or_else(|| "og-image.png".to_string())
    };

    match image.save(&path) {
        Ok(written) => {
            console.success(&format!("OG image written to {}", written.display()));
            Ok(())
        }
        Err(e) => Err(laravel::Error::msg(e.to_string())),
    }
}
