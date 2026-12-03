use image::ImageResult;

use crate::{Format, Image, ImageConfig};

/// Entry point for image work in an app: reads images and encodes them
/// with the app's configured defaults.
///
/// ```rust
/// use rupirate_image::ImageManager;
///
/// let manager = ImageManager::new(Default::default());
/// let thumbnail = manager
///     .solid(800, 600, [200, 100, 50])
///     .thumbnail(400, 400);
/// let bytes = manager.encode(&thumbnail, None).unwrap();
/// ```
#[derive(Clone, Debug)]
pub struct ImageManager {
    config: ImageConfig,
}

impl ImageManager {
    pub fn new(config: ImageConfig) -> Self {
        Self { config }
    }

    /// The config this manager was built with.
    pub fn config(&self) -> &ImageConfig {
        &self.config
    }

    /// Decode an image from bytes.
    pub fn read(&self, bytes: impl AsRef<[u8]>) -> ImageResult<Image> {
        Image::read(bytes)
    }

    /// Decode an image from a file.
    pub fn open(&self, path: impl AsRef<std::path::Path>) -> ImageResult<Image> {
        Image::open(path)
    }

    /// A blank black image.
    pub fn create(&self, width: u32, height: u32) -> Image {
        Image::new(width, height)
    }

    /// A solid-colour image.
    pub fn solid(&self, width: u32, height: u32, rgb: [u8; 3]) -> Image {
        Image::solid(width, height, rgb)
    }

    /// Encode an image. With no format, the configured default is used
    /// (and the configured JPEG quality when that default is JPEG).
    pub fn encode(&self, image: &Image, format: Option<Format>) -> ImageResult<Vec<u8>> {
        let format = match format {
            Some(format) => format,
            None => self
                .config
                .default_format()
                .with_quality(self.config.jpeg_quality()),
        };
        image.encode(format)
    }
}
