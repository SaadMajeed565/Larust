//! The `Media` row and image conversions — pure logic, no framework.

use image::ImageFormat;
use std::io::Cursor;

/// One attached file. `model_type` / `model_id` identify the owning model
/// (e.g. `post` / `42`), `collection_name` groups attachments
/// (`"images"`, `"downloads"`, ...), like Spatie Media Library.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, laravel::db::FromRow)]
pub struct Media {
    pub id: i64,
    pub model_type: String,
    pub model_id: i64,
    pub collection_name: String,
    pub name: String,
    pub file_name: String,
    pub mime_type: Option<String>,
    pub disk: String,
    pub size: i64,
    /// JSON array of conversion names generated for this file.
    #[db(json)]
    pub conversions: Option<Vec<String>>,
    pub order_column: i64,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

/// One image conversion: a resized variant of an image, e.g. a thumbnail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversion {
    /// Conversion name, used in the file name and URL.
    pub name: String,
    /// Maximum width / height; the image is scaled to fit inside the box.
    pub width: u32,
    pub height: u32,
}

impl Conversion {
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            name: name.into(),
            width,
            height,
        }
    }

    /// File name of the converted file, e.g. `thumb-photo.jpg`.
    /// Both parts are sanitized to a single path segment, so a
    /// caller-supplied conversion name or file name cannot escape the
    /// conversions directory with `../`.
    pub fn file_name(&self, original: &str) -> String {
        format!(
            "{}-{}",
            sanitize_file_name(&self.name),
            sanitize_file_name(original)
        )
    }
}

/// Reduce a caller-supplied file name to a single safe path segment:
/// everything up to the last `/` or `\` is dropped, so `../`, absolute
/// paths, and Windows-style traversals can never escape the directory
/// it is joined onto. Empty, `.`, and `..` results become `"file"`.
pub fn sanitize_file_name(file_name: &str) -> String {
    let base = file_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    // Strip NULs / other controls: a `\0` in the name truncates on many
    // OS path APIs and can hide a different extension after the NUL.
    let cleaned: String = base.chars().filter(|c| !c.is_control()).collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "file".to_string()
    } else {
        cleaned
    }
}

/// The conversions generated for every image by default.
pub fn default_conversions() -> Vec<Conversion> {
    vec![
        Conversion::new("thumb", 150, 150),
        Conversion::new("preview", 800, 800),
    ]
}

/// Whether a MIME type is an image we can generate conversions for.
///
/// Deliberately excludes `image/svg+xml`: SVG is not rasterized by the
/// `image` crate, and serving uploaded SVG under an image MIME is an XSS
/// footgun when the app copies `mime_type` into `Content-Type`.
pub fn is_image_mime(mime_type: Option<&str>) -> bool {
    mime_type.is_some_and(|m| {
        let lower = m.to_ascii_lowercase();
        if !lower.starts_with("image/") {
            return false;
        }
        !matches!(lower.as_str(), "image/svg+xml" | "image/svg")
    })
}

/// Hard caps for decoding untrusted uploads: a crafted "image" that
/// expands to gigabytes must not take the process down.
const MAX_IMAGE_DIMENSION: u32 = 8_192;
const MAX_IMAGE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;

fn decode_limited_image(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| "unreadable image".to_string())?;
    let mut reader = reader;
    if let Some(format) = reader.format() {
        match format {
            ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::WebP
            | ImageFormat::Gif
            | ImageFormat::Bmp
            | ImageFormat::Tiff => {}
            _ => return Err("unsupported image format".to_string()),
        }
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC_BYTES);
    reader.limits(limits);
    reader.decode().map_err(|_| "failed to decode image".to_string())
}

/// Resize `bytes` (any format the `image` crate reads) to fit inside the
/// conversion's box, returning PNG bytes. Returns an error when the bytes
/// are not a readable image, or when decoding would exceed the size limits.
pub fn generate_conversion(bytes: &[u8], conversion: &Conversion) -> Result<Vec<u8>, String> {
    let img = decode_limited_image(bytes)?;
    let resized = img.thumbnail(conversion.width, conversion.height);
    let mut out = Cursor::new(Vec::new());
    resized
        .write_to(&mut out, ImageFormat::Png)
        .map_err(|_| "failed to encode conversion".to_string())?;
    Ok(out.into_inner())
}

/// Decode-check (with the same limits as conversions) whether bytes are a
/// supported raster image. Used to avoid trusting caller-supplied MIME alone.
pub fn bytes_are_convertible_image(bytes: &[u8]) -> bool {
    decode_limited_image(bytes).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbImage::new(width, height);
        let mut out = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut out, ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn conversion_file_name_prefixes_the_name() {
        assert_eq!(
            Conversion::new("thumb", 150, 150).file_name("photo.jpg"),
            "thumb-photo.jpg"
        );
    }

    #[test]
    fn image_mime_detection() {
        assert!(is_image_mime(Some("image/png")));
        assert!(is_image_mime(Some("image/jpeg")));
        assert!(!is_image_mime(Some("application/pdf")));
        assert!(!is_image_mime(Some("image/svg+xml")));
        assert!(!is_image_mime(None));
    }

    #[test]
    fn conversion_rejects_dimensions_above_limit() {
        let bytes = png_bytes(MAX_IMAGE_DIMENSION + 1, 1);
        assert!(generate_conversion(&bytes, &Conversion::new("thumb", 100, 100)).is_err());
    }

    #[test]
    fn mime_spoof_does_not_count_as_convertible() {
        assert!(!bytes_are_convertible_image(b"not an image"));
    }

    #[test]
    fn conversion_resizes_inside_the_box() {
        let bytes = png_bytes(400, 200);
        let out = generate_conversion(&bytes, &Conversion::new("thumb", 100, 100)).unwrap();
        let img = image::load_from_memory(&out).unwrap();
        assert_eq!(img.width(), 100);
        assert_eq!(img.height(), 50);
    }

    #[test]
    fn conversion_rejects_non_images() {
        assert!(generate_conversion(b"not an image", &Conversion::new("thumb", 100, 100)).is_err());
    }
}
