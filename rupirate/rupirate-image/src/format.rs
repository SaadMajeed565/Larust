use std::path::Path;

/// An image encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg {
        /// Quality 1–100 (ignored for other formats).
        quality: u8,
    },
    Gif,
    WebP,
    Bmp,
}

impl Format {
    /// Parse a format name: `png`, `jpg`/`jpeg`, `gif`, `webp`, `bmp`
    /// (case-insensitive). JPEG without a quality uses 90.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "png" => Format::Png,
            "jpg" | "jpeg" => Format::Jpeg { quality: 90 },
            "gif" => Format::Gif,
            "webp" => Format::WebP,
            "bmp" => Format::Bmp,
            _ => return None,
        })
    }

    /// Guess the format from a file path's extension.
    pub fn from_path(path: impl AsRef<Path>) -> Option<Self> {
        path.as_ref()
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(Format::from_name)
    }

    /// The file extension for this format.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpeg { .. } => "jpg",
            Format::Gif => "gif",
            Format::WebP => "webp",
            Format::Bmp => "bmp",
        }
    }

    /// The JPEG quality, or `None` for formats without one.
    pub fn quality(self) -> Option<u8> {
        match self {
            Format::Jpeg { quality } => Some(quality),
            _ => None,
        }
    }

    /// The same format with a different JPEG quality.
    pub fn with_quality(self, quality: u8) -> Self {
        match self {
            Format::Jpeg { .. } => Format::Jpeg {
                quality: quality.clamp(1, 100),
            },
            other => other,
        }
    }

    pub(crate) fn to_image_format(self) -> image::ImageFormat {
        match self {
            Format::Png => image::ImageFormat::Png,
            Format::Jpeg { .. } => image::ImageFormat::Jpeg,
            Format::Gif => image::ImageFormat::Gif,
            Format::WebP => image::ImageFormat::WebP,
            Format::Bmp => image::ImageFormat::Bmp,
        }
    }
}

impl Default for Format {
    fn default() -> Self {
        Format::Png
    }
}

impl std::fmt::Display for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Format::Png => "png",
            Format::Jpeg { .. } => "jpeg",
            Format::Gif => "gif",
            Format::WebP => "webp",
            Format::Bmp => "bmp",
        })
    }
}
