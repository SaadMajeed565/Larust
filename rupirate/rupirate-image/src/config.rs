use laravel::config::Section;

use crate::Format;

/// Image defaults for the app.
#[derive(Clone, Debug, Section)]
pub struct ImageConfig {
    /// Format used when an operation doesn't name one: `png`, `jpeg`,
    /// `gif`, `webp` or `bmp`.
    #[env("IMAGE_DEFAULT_FORMAT", default = "png")]
    pub default_format: String,

    /// JPEG quality (1–100) used when no quality is given.
    #[env("IMAGE_JPEG_QUALITY", default = 90)]
    pub jpeg_quality: u8,
}

impl ImageConfig {
    /// The default format, parsed; falls back to PNG on a bad value.
    pub fn default_format(&self) -> Format {
        Format::from_name(&self.default_format).unwrap_or(Format::Png)
    }

    /// JPEG quality clamped to 1–100.
    pub fn jpeg_quality(&self) -> u8 {
        self.jpeg_quality.clamp(1, 100)
    }
}
