//! Image manipulation with a Spatie-style fluent API.
//!
//! [`Image::load`] reads an image, the chainable methods transform it,
//! and [`Image::save`] writes it back — format picked from the output
//! extension, JPEG quality configurable. This is the Spatie Image
//! package's shape, built on the `image` crate; it is distinct from
//! `rupirate-image` (Intervention-style), which another worker builds.
//!
//! ```rust
//! use rupirate_spatie_image::Image;
//!
//! // let image = Image::load("photo.jpg").unwrap()
//! //     .resize(800, 600)
//! //     .grayscale()
//! //     .blur(1.5);
//! // image.save("photo-small.jpg").unwrap();
//! ```

use std::path::Path;
use thiserror::Error;

/// Errors that can occur while manipulating an image.
#[derive(Debug, Error)]
pub enum ImageError {
    /// The image could not be read.
    #[error("could not read image {path}: {source}")]
    Unreadable {
        /// The image path.
        path: String,
        /// The underlying error.
        #[source]
        source: image::ImageError,
    },
    /// The image could not be written.
    #[error("could not write image {path}: {source}")]
    Unwritable {
        /// The image path.
        path: String,
        /// The underlying error.
        #[source]
        source: image::ImageError,
    },
    /// The output format could not be determined from the extension.
    #[error("unsupported output format for {0} (expected .png, .jpg, .jpeg, .gif, .webp or .bmp)")]
    UnsupportedFormat(String),
    /// An image operation received an invalid argument.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

/// An image being manipulated, with a fluent API.
#[derive(Debug, Clone)]
pub struct Image {
    image: image::DynamicImage,
    quality: u8,
}

impl Image {
    /// Load an image from a file (format detected from its contents).
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ImageError> {
        let path = path.as_ref();
        let image = image::open(path).map_err(|e| ImageError::Unreadable {
            path: path.display().to_string(),
            source: e,
        })?;
        Ok(Self { image, quality: 85 })
    }

    /// Load an image from bytes in memory.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ImageError> {
        let image = image::load_from_memory(bytes).map_err(|e| ImageError::Unreadable {
            path: "<bytes>".to_string(),
            source: e,
        })?;
        Ok(Self { image, quality: 85 })
    }

    /// The image's width in pixels.
    pub fn width(&self) -> u32 {
        self.image.width()
    }

    /// The image's height in pixels.
    pub fn height(&self) -> u32 {
        self.image.height()
    }

    /// JPEG quality used when saving as `.jpg` (1–100, default 85).
    pub fn quality(mut self, quality: u8) -> Self {
        self.quality = quality.clamp(1, 100);
        self
    }

    /// Resize to exactly `width` × `height` (may change the aspect
    /// ratio).
    pub fn resize(mut self, width: u32, height: u32) -> Self {
        self.image = self.image.resize_exact(
            width.max(1),
            height.max(1),
            image::imageops::FilterType::Lanczos3,
        );
        self
    }

    /// Resize to `width`, keeping the aspect ratio.
    pub fn width_to(mut self, width: u32) -> Self {
        let height = (self.image.height() as f64 * width as f64 / self.image.width() as f64)
            .round() as u32;
        self.image = self.image.resize_exact(
            width.max(1),
            height.max(1),
            image::imageops::FilterType::Lanczos3,
        );
        self
    }

    /// Resize to `height`, keeping the aspect ratio.
    pub fn height_to(mut self, height: u32) -> Self {
        let width = (self.image.width() as f64 * height as f64 / self.image.height() as f64)
            .round() as u32;
        self.image = self.image.resize_exact(
            width.max(1),
            height.max(1),
            image::imageops::FilterType::Lanczos3,
        );
        self
    }

    /// Resize to fit inside `width` × `height`, keeping the aspect
    /// ratio (never enlarges).
    pub fn fit(mut self, width: u32, height: u32) -> Self {
        if self.image.width() <= width && self.image.height() <= height {
            return self;
        }
        self.image = self.image.thumbnail(width, height);
        self
    }

    /// Crop a `width` × `height` rectangle starting at (`x`, `y`).
    pub fn crop(mut self, x: u32, y: u32, width: u32, height: u32) -> Result<Self, ImageError> {
        if x + width > self.image.width() || y + height > self.image.height() {
            return Err(ImageError::InvalidArgument(format!(
                "crop {width}x{height} at ({x},{y}) exceeds image {}x{}",
                self.image.width(),
                self.image.height()
            )));
        }
        self.image = self.image.crop_imm(x, y, width, height);
        Ok(self)
    }

    /// Gaussian blur with the given sigma.
    pub fn blur(mut self, sigma: f32) -> Self {
        self.image = self.image.blur(sigma);
        self
    }

    /// Convert to grayscale.
    pub fn grayscale(mut self) -> Self {
        self.image = self.image.grayscale();
        self
    }

    /// Rotate clockwise by 90, 180 or 270 degrees.
    pub fn rotate(mut self, degrees: u16) -> Result<Self, ImageError> {
        self.image = match degrees % 360 {
            0 => self.image,
            90 => self.image.rotate90(),
            180 => self.image.rotate180(),
            270 => self.image.rotate270(),
            other => {
                return Err(ImageError::InvalidArgument(format!(
                    "rotation must be 90, 180 or 270 degrees, got {other}"
                )));
            }
        };
        Ok(self)
    }

    /// Flip horizontally (mirror left-right).
    pub fn flip_horizontal(mut self) -> Self {
        self.image = self.image.fliph();
        self
    }

    /// Flip vertically (mirror top-bottom).
    pub fn flip_vertical(mut self) -> Self {
        self.image = self.image.flipv();
        self
    }

    /// Adjust brightness: positive brightens, negative darkens
    /// (range roughly -100..100).
    pub fn brightness(mut self, value: i32) -> Self {
        self.image = self.image.brighten(value);
        self
    }

    /// Adjust contrast: -100..100, 0 is unchanged.
    pub fn contrast(mut self, value: f32) -> Self {
        self.image = self.image.adjust_contrast(value);
        self
    }

    /// Overlay another image at (`x`, `y`) — a watermark.
    pub fn watermark(mut self, overlay: &Image, x: i64, y: i64) -> Self {
        image::imageops::overlay(&mut self.image, &overlay.image, x, y);
        self
    }

    /// Save the image. The format is picked from the file extension
    /// (`.png`, `.jpg`/`.jpeg`, `.gif`, `.webp`, `.bmp`).
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ImageError> {
        let path = path.as_ref();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let result = match ext.as_str() {
            "jpg" | "jpeg" => {
                let file = std::fs::File::create(path).map_err(|e| ImageError::Unwritable {
                    path: path.display().to_string(),
                    source: image::ImageError::IoError(e),
                })?;
                let mut encoder =
                    image::codecs::jpeg::JpegEncoder::new_with_quality(file, self.quality);
                encoder
                    .encode_image(&self.image)
                    .map_err(|e| ImageError::Unwritable {
                        path: path.display().to_string(),
                        source: e,
                    })
            }
            "png" | "gif" | "webp" | "bmp" => self.image.save(path).map_err(|e| {
                ImageError::Unwritable {
                    path: path.display().to_string(),
                    source: e,
                }
            }),
            _ => {
                return Err(ImageError::UnsupportedFormat(
                    path.display().to_string(),
                ));
            }
        };
        result
    }

    /// The underlying `DynamicImage`, for operations not covered here.
    pub fn into_inner(self) -> image::DynamicImage {
        self.image
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, ImageBuffer, Rgb};

    fn test_image() -> Image {
        // A 20x10 image: left half red, right half blue.
        let mut buf: ImageBuffer<Rgb<u8>, Vec<u8>> = ImageBuffer::new(20, 10);
        for (x, _y, pixel) in buf.enumerate_pixels_mut() {
            *pixel = if x < 10 {
                Rgb([255, 0, 0])
            } else {
                Rgb([0, 0, 255])
            };
        }
        Image {
            image: image::DynamicImage::ImageRgb8(buf),
            quality: 85,
        }
    }

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("rupirate-spatie-image-{name}"))
    }

    #[test]
    fn resize_changes_dimensions() {
        let img = test_image().resize(8, 4);
        assert_eq!(img.width(), 8);
        assert_eq!(img.height(), 4);
    }

    #[test]
    fn width_to_keeps_aspect_ratio() {
        let img = test_image().width_to(10);
        assert_eq!(img.width(), 10);
        assert_eq!(img.height(), 5);
    }

    #[test]
    fn height_to_keeps_aspect_ratio() {
        let img = test_image().height_to(5);
        assert_eq!(img.width(), 10);
        assert_eq!(img.height(), 5);
    }

    #[test]
    fn fit_never_enlarges() {
        let img = test_image().fit(100, 100);
        assert_eq!(img.width(), 20);
        assert_eq!(img.height(), 10);
        let img = test_image().fit(10, 10);
        assert_eq!(img.width(), 10);
        assert_eq!(img.height(), 5);
    }

    #[test]
    fn crop_and_invalid_crop() {
        let img = test_image().crop(0, 0, 10, 10).unwrap();
        assert_eq!(img.width(), 10);
        assert_eq!(img.height(), 10);
        assert!(matches!(
            test_image().crop(15, 0, 10, 10).unwrap_err(),
            ImageError::InvalidArgument(_)
        ));
    }

    #[test]
    fn grayscale_makes_channels_equal() {
        let img = test_image().grayscale();
        let pixel = img.image.get_pixel(0, 0);
        assert_eq!(pixel[0], pixel[1]);
        assert_eq!(pixel[1], pixel[2]);
    }

    #[test]
    fn rotate_swaps_dimensions() {
        let img = test_image().rotate(90).unwrap();
        assert_eq!(img.width(), 10);
        assert_eq!(img.height(), 20);
        assert!(matches!(
            test_image().rotate(45).unwrap_err(),
            ImageError::InvalidArgument(_)
        ));
    }

    #[test]
    fn flip_horizontal_swaps_halves() {
        let img = test_image().flip_horizontal();
        // Left half was red; after flipping it is blue.
        assert_eq!(img.image.get_pixel(0, 0)[2], 255);
        assert_eq!(img.image.get_pixel(19, 0)[0], 255);
    }

    #[test]
    fn chained_operations_and_png_round_trip() {
        let path = temp_path("chain.png");
        test_image()
            .resize(10, 5)
            .grayscale()
            .save(&path)
            .unwrap();
        let loaded = Image::load(&path).unwrap();
        assert_eq!(loaded.width(), 10);
        assert_eq!(loaded.height(), 5);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn jpeg_save_respects_extension_and_quality() {
        let path = temp_path("quality.jpg");
        test_image().quality(50).save(&path).unwrap();
        assert!(path.exists());
        let loaded = Image::load(&path).unwrap();
        assert_eq!(loaded.width(), 20);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn unsupported_output_format_is_an_error() {
        assert!(matches!(
            test_image().save("/tmp/out.tiff").unwrap_err(),
            ImageError::UnsupportedFormat(_)
        ));
    }

    #[test]
    fn missing_input_file_is_an_error() {
        assert!(matches!(
            Image::load("/tmp/definitely-not-an-image-xyz.png").unwrap_err(),
            ImageError::Unreadable { .. }
        ));
    }

    #[test]
    fn watermark_overlays_another_image() {
        let base = test_image();
        let mark = test_image().resize(4, 4).grayscale();
        let img = base.watermark(&mark, 0, 0);
        assert_eq!(img.width(), 20);
        assert_eq!(img.height(), 10);
    }
}
