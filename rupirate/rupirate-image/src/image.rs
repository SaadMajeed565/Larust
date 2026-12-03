use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, GenericImageView, ImageResult, Rgba};

/// Where a watermark sits on the image (10px from the edges, except
/// [`Position::Center`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
}

/// An image being edited. Operations chain by value, Intervention-style:
///
/// ```rust
/// use rupirate_image::{Format, Image};
///
/// let png = Image::solid(800, 600, [200, 100, 50])
///     .resize(800, 600)
///     .grayscale()
///     .encode(Format::Jpeg { quality: 85 })
///     .unwrap();
/// ```
#[derive(Clone, Debug)]
pub struct Image {
    inner: DynamicImage,
}

impl Image {
    /// Decode an image from bytes (PNG, JPEG, GIF, WebP, BMP, ...).
    pub fn read(bytes: impl AsRef<[u8]>) -> ImageResult<Self> {
        Ok(Self {
            inner: image::load_from_memory(bytes.as_ref())?,
        })
    }

    /// Decode an image from a file.
    pub fn open(path: impl AsRef<std::path::Path>) -> ImageResult<Self> {
        Ok(Self {
            inner: image::open(path)?,
        })
    }

    /// Wrap a [`DynamicImage`] from the `image` crate.
    pub fn from_dynamic(image: DynamicImage) -> Self {
        Self { inner: image }
    }

    /// A blank black image.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            inner: DynamicImage::new_rgb8(width.max(1), height.max(1)),
        }
    }

    /// A solid-colour image.
    pub fn solid(width: u32, height: u32, rgb: [u8; 3]) -> Self {
        let mut buffer = image::RgbImage::new(width.max(1), height.max(1));
        for pixel in buffer.pixels_mut() {
            *pixel = image::Rgb(rgb);
        }
        Self {
            inner: DynamicImage::ImageRgb8(buffer),
        }
    }

    /// The width, in pixels.
    pub fn width(&self) -> u32 {
        self.inner.width()
    }

    /// The height, in pixels.
    pub fn height(&self) -> u32 {
        self.inner.height()
    }

    /// `(width, height)`.
    pub fn dimensions(&self) -> (u32, u32) {
        self.inner.dimensions()
    }

    /// The colour of one pixel.
    pub fn pixel(&self, x: u32, y: u32) -> Rgba<u8> {
        self.inner.get_pixel(x, y)
    }

    /// The raw RGBA8 bytes, row-major.
    pub fn rgba8_bytes(&self) -> Vec<u8> {
        self.inner.to_rgba8().into_raw()
    }

    /// Resize to fit inside `width` × `height`, keeping the aspect ratio
    /// (never stretches; never crops).
    pub fn resize(mut self, width: u32, height: u32) -> Self {
        self.inner = self
            .inner
            .resize(width.max(1), height.max(1), FilterType::Lanczos3);
        self
    }

    /// Resize to exactly `width` × `height`, stretching if the aspect
    /// ratio differs.
    pub fn resize_exact(mut self, width: u32, height: u32) -> Self {
        let buffer = image::imageops::resize(
            &self.inner,
            width.max(1),
            height.max(1),
            FilterType::Lanczos3,
        );
        self.inner = DynamicImage::ImageRgba8(buffer);
        self
    }

    /// Resize to fill `width` × `height`, then crop the centre (the
    /// "cover" fit: no letterboxing, no stretching).
    pub fn cover(mut self, width: u32, height: u32) -> Self {
        let (width, height) = (width.max(1), height.max(1));
        let (current_width, current_height) = self.dimensions();
        let scale = (width as f32 / current_width as f32)
            .max(height as f32 / current_height as f32);
        let scaled_width = (current_width as f32 * scale).ceil() as u32;
        let scaled_height = (current_height as f32 * scale).ceil() as u32;
        let resized = self
            .inner
            .resize(scaled_width, scaled_height, FilterType::Lanczos3);
        self.inner = resized.crop_imm(
            (scaled_width - width) / 2,
            (scaled_height - height) / 2,
            width,
            height,
        );
        self
    }

    /// Scale by a factor (`0.5` halves each side, `2.0` doubles them).
    pub fn scale(self, factor: f32) -> Self {
        let (width, height) = self.dimensions();
        let factor = factor.max(0.0);
        self.resize(
            ((width as f32 * factor).round() as u32).max(1),
            ((height as f32 * factor).round() as u32).max(1),
        )
    }

    /// A thumbnail: like [`Image::resize`], but never enlarges.
    pub fn thumbnail(mut self, width: u32, height: u32) -> Self {
        self.inner = self.inner.thumbnail(width.max(1), height.max(1));
        self
    }

    /// Crop a rectangle. The rectangle is clamped to the image, so
    /// cropping past an edge crops to the edge instead of failing.
    pub fn crop(mut self, x: u32, y: u32, width: u32, height: u32) -> Self {
        let (image_width, image_height) = self.dimensions();
        let x = x.min(image_width.saturating_sub(1));
        let y = y.min(image_height.saturating_sub(1));
        let width = width.min(image_width - x).max(1);
        let height = height.min(image_height - y).max(1);
        self.inner = self.inner.crop_imm(x, y, width, height);
        self
    }

    /// Rotate 90° clockwise.
    pub fn rotate90(mut self) -> Self {
        self.inner = self.inner.rotate90();
        self
    }

    /// Rotate 180°.
    pub fn rotate180(mut self) -> Self {
        self.inner = self.inner.rotate180();
        self
    }

    /// Rotate 90° counter-clockwise.
    pub fn rotate270(mut self) -> Self {
        self.inner = self.inner.rotate270();
        self
    }

    /// Mirror left–right.
    pub fn flip_horizontal(mut self) -> Self {
        self.inner = self.inner.fliph();
        self
    }

    /// Mirror top–bottom.
    pub fn flip_vertical(mut self) -> Self {
        self.inner = self.inner.flipv();
        self
    }

    /// Convert to grayscale.
    pub fn grayscale(mut self) -> Self {
        self.inner = self.inner.grayscale();
        self
    }

    /// Invert every colour.
    pub fn invert(mut self) -> Self {
        self.inner.invert();
        self
    }

    /// Gaussian blur; `sigma` is the blur radius in pixels.
    pub fn blur(mut self, sigma: f32) -> Self {
        self.inner = self.inner.blur(sigma.max(0.0));
        self
    }

    /// Sharpen; larger `sigma` sharpens more coarsely, `threshold`
    /// (0–255) leaves near-flat areas alone.
    pub fn sharpen(mut self, sigma: f32, threshold: i32) -> Self {
        self.inner = self.inner.unsharpen(sigma.max(0.0), threshold);
        self
    }

    /// Brighten (`value` > 0) or darken (`value` < 0); −255 to 255.
    pub fn brightness(mut self, value: i32) -> Self {
        self.inner = self.inner.brighten(value);
        self
    }

    /// Adjust contrast; `0.0` is no change, negative lowers it.
    pub fn contrast(mut self, value: f32) -> Self {
        self.inner = self.inner.adjust_contrast(value);
        self
    }

    /// Overlay another image at `position`, at `opacity` (0.0 transparent
    /// to 1.0 opaque). A watermark larger than the image is scaled down
    /// to fit first.
    pub fn watermark(mut self, mark: &Image, position: Position, opacity: f32) -> Self {
        let (width, height) = self.dimensions();
        let mut overlay = mark.inner.clone();
        let (mark_width, mark_height) = overlay.dimensions();
        if mark_width > width || mark_height > height {
            overlay = overlay.thumbnail(width, height);
        }
        let (mark_width, mark_height) = overlay.dimensions();
        let mut rgba = overlay.to_rgba8();
        let opacity = opacity.clamp(0.0, 1.0);
        for pixel in rgba.pixels_mut() {
            pixel[3] = (pixel[3] as f32 * opacity) as u8;
        }
        let padding = 10;
        let (x, y) = match position {
            Position::TopLeft => (padding, padding),
            Position::TopRight => (width.saturating_sub(mark_width + padding), padding),
            Position::BottomLeft => (padding, height.saturating_sub(mark_height + padding)),
            Position::BottomRight => (
                width.saturating_sub(mark_width + padding),
                height.saturating_sub(mark_height + padding),
            ),
            Position::Center => (
                width.saturating_sub(mark_width) / 2,
                height.saturating_sub(mark_height) / 2,
            ),
        };
        let mut base = self.inner.to_rgba8();
        image::imageops::overlay(&mut base, &rgba, x as i64, y as i64);
        self.inner = DynamicImage::ImageRgba8(base);
        self
    }

    /// Encode to bytes in `format`. JPEG uses the format's quality.
    pub fn encode(&self, format: crate::Format) -> ImageResult<Vec<u8>> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        match format {
            crate::Format::Jpeg { quality } => {
                let rgb = self.inner.to_rgb8();
                let mut encoder = JpegEncoder::new_with_quality(&mut buffer, quality);
                encoder.encode(&rgb, rgb.width(), rgb.height(), ExtendedColorType::Rgb8)?;
            }
            other => {
                self.inner.write_to(&mut buffer, other.to_image_format())?;
            }
        }
        Ok(buffer.into_inner())
    }

    /// Write to a file, inferring the format from its extension
    /// (JPEG: quality 90).
    pub fn save(&self, path: impl AsRef<std::path::Path>) -> ImageResult<()> {
        let path = path.as_ref();
        let format = crate::Format::from_path(path).ok_or_else(|| {
            image::ImageError::IoError(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("unknown image extension for {}", path.display()),
            ))
        })?;
        let bytes = self.encode(format)?;
        std::fs::write(path, bytes).map_err(image::ImageError::IoError)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red_square() -> Image {
        Image::solid(100, 100, [255, 0, 0])
    }

    #[test]
    fn resize_keeps_aspect_ratio() {
        let image = Image::solid(200, 100, [10, 20, 30]).resize(100, 100);
        assert_eq!(image.dimensions(), (100, 50));
    }

    #[test]
    fn resize_exact_stretches() {
        let image = Image::solid(200, 100, [10, 20, 30]).resize_exact(50, 50);
        assert_eq!(image.dimensions(), (50, 50));
    }

    #[test]
    fn cover_fills_without_letterbox() {
        let image = Image::solid(200, 100, [10, 20, 30]).cover(50, 50);
        assert_eq!(image.dimensions(), (50, 50));
    }

    #[test]
    fn crop_clamps_to_the_image() {
        let image = red_square().crop(90, 90, 100, 100);
        assert_eq!(image.dimensions(), (10, 10));
    }

    #[test]
    fn rotations_swap_dimensions() {
        assert_eq!(red_square().rotate90().dimensions(), (100, 100));
        let wide = Image::solid(200, 100, [1, 2, 3]).rotate90();
        assert_eq!(wide.dimensions(), (100, 200));
    }

    #[test]
    fn grayscale_makes_equal_channels() {
        let pixel = red_square().grayscale().pixel(0, 0);
        assert_eq!(pixel[0], pixel[1]);
        assert_eq!(pixel[1], pixel[2]);
    }

    #[test]
    fn invert_flips_colours() {
        let pixel = red_square().invert().pixel(0, 0);
        assert_eq!([pixel[0], pixel[1], pixel[2]], [0, 255, 255]);
    }

    #[test]
    fn watermark_paints_over_the_corner() {
        let mark = Image::solid(20, 20, [0, 0, 255]);
        let image = red_square().watermark(&mark, Position::BottomRight, 1.0);
        // The 20px mark sits 10px from the corner, so (75, 75) is inside it.
        let pixel = image.pixel(75, 75);
        assert_eq!([pixel[0], pixel[1], pixel[2]], [0, 0, 255]);
    }

    #[test]
    fn png_round_trips() {
        let bytes = red_square().encode(crate::Format::Png).unwrap();
        let decoded = Image::read(bytes).unwrap();
        assert_eq!(decoded.dimensions(), (100, 100));
        assert_eq!(decoded.pixel(0, 0)[0], 255);
    }

    #[test]
    fn jpeg_round_trips_within_tolerance() {
        let bytes = red_square()
            .encode(crate::Format::Jpeg { quality: 95 })
            .unwrap();
        let decoded = Image::read(bytes).unwrap();
        assert_eq!(decoded.dimensions(), (100, 100));
        // JPEG is lossy; red must survive, roughly.
        assert!(decoded.pixel(50, 50)[0] > 200);
    }

    #[test]
    fn reading_garbage_fails() {
        assert!(Image::read(b"this is not an image").is_err());
    }
}
