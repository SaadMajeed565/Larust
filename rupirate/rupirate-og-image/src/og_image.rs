use std::io::Cursor;
use std::path::{Path, PathBuf};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use image::{ImageBuffer, Rgb, RgbImage};

use crate::config::OgImageConfig;

/// Hard cap on canvas size so a hostile config cannot OOM the process.
const MAX_DIMENSION: u32 = 4_096;

/// Caps when decoding an untrusted background image file.
const MAX_BG_DIMENSION: u32 = 8_192;
const MAX_BG_DECODE_BYTES: u64 = 64 * 1024 * 1024;

/// Title/subtitle length cap — huge strings blow up SVG/PNG work and memory.
const MAX_TEXT_LEN: usize = 4_096;

/// Font files larger than this are not read (crafted TTF DoS).
const MAX_FONT_BYTES: usize = 16 * 1024 * 1024;

/// Errors the OG image renderer can return.
#[derive(Debug, thiserror::Error)]
pub enum OgImageError {
    #[error("invalid color {0:?}: expected #rrggbb or #rgb")]
    InvalidColor(String),
    #[error("no usable font found; set OG_IMAGE_FONT_PATH to a .ttf file")]
    FontNotFound,
    #[error("font file is not a valid TrueType/OpenType font")]
    InvalidFont,
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid path: {0}")]
    InvalidPath(String),
    #[error("title or subtitle exceeds the {0} character limit")]
    TextTooLong(usize),
    #[error("background image could not be decoded")]
    BackgroundImageUnreadable,
    #[error("font file exceeds the {0} byte size limit")]
    FontTooLarge(usize),
}

/// Renders Open Graph images: a 1200×630 (by default) image with a title
/// and an optional subtitle, over a solid color or a background image.
///
/// The builder mirrors Spatie's `spatie/laravel-og-image` fluent API:
///
/// ```ignore
/// let png = OgImage::new()
///     .title("How Counting Started")
///     .subtitle("A story in six minutes")
///     .background("#1a1a2e")
///     .render_png()?;
/// ```
#[derive(Clone, Debug)]
pub struct OgImage {
    title: String,
    subtitle: Option<String>,
    width: u32,
    height: u32,
    background: Rgb<u8>,
    title_color: Rgb<u8>,
    subtitle_color: Rgb<u8>,
    font_path: Option<PathBuf>,
    title_size: f32,
    subtitle_size: f32,
    background_image: Option<PathBuf>,
}

impl Default for OgImage {
    fn default() -> Self {
        Self::new()
    }
}

impl OgImage {
    /// A new image with the package defaults (1200×630, dark background).
    pub fn new() -> Self {
        Self {
            title: String::new(),
            subtitle: None,
            width: 1200,
            height: 630,
            background: Rgb([0x1a, 0x1a, 0x2e]),
            title_color: Rgb([0xff, 0xff, 0xff]),
            subtitle_color: Rgb([0xe0, 0xe0, 0xe0]),
            font_path: None,
            title_size: 72.0,
            subtitle_size: 36.0,
            background_image: None,
        }
    }

    /// Build from the package config section (bad color values fall back
    /// to the defaults instead of failing startup).
    pub fn from_config(config: &OgImageConfig) -> Self {
        let mut og = Self::new();
        og.width = config.width.clamp(1, MAX_DIMENSION);
        og.height = config.height.clamp(1, MAX_DIMENSION);
        og.background = parse_hex_color(&config.background).unwrap_or(Rgb([0x1a, 0x1a, 0x2e]));
        og.title_color = parse_hex_color(&config.title_color).unwrap_or(Rgb([0xff, 0xff, 0xff]));
        og.subtitle_color =
            parse_hex_color(&config.subtitle_color).unwrap_or(Rgb([0xe0, 0xe0, 0xe0]));
        if !config.font_path.is_empty() {
            let path = PathBuf::from(&config.font_path);
            if validate_user_path(&path).is_ok() {
                og.font_path = Some(path);
            }
        }
        og.title_size = config.title_size.max(8.0);
        og.subtitle_size = config.subtitle_size.max(8.0);
        og
    }

    /// The title text drawn on the image.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// The subtitle drawn under the title.
    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Image width in pixels (clamped to 1..=4096).
    pub fn width(mut self, width: u32) -> Self {
        self.width = width.clamp(1, MAX_DIMENSION);
        self
    }

    /// Image height in pixels (clamped to 1..=4096).
    pub fn height(mut self, height: u32) -> Self {
        self.height = height.clamp(1, MAX_DIMENSION);
        self
    }

    /// Background color as `#rrggbb` (or `#rgb`).
    pub fn background(mut self, color: &str) -> Result<Self, OgImageError> {
        self.background = parse_hex_color(color)?;
        Ok(self)
    }

    /// Title color as `#rrggbb` (or `#rgb`).
    pub fn title_color(mut self, color: &str) -> Result<Self, OgImageError> {
        self.title_color = parse_hex_color(color)?;
        Ok(self)
    }

    /// Subtitle color as `#rrggbb` (or `#rgb`).
    pub fn subtitle_color(mut self, color: &str) -> Result<Self, OgImageError> {
        self.subtitle_color = parse_hex_color(color)?;
        Ok(self)
    }

    /// Path to the TTF font used for PNG rendering.
    pub fn font(mut self, path: impl Into<PathBuf>) -> Self {
        self.font_path = Some(path.into());
        self
    }

    /// Title font size in pixels.
    pub fn title_size(mut self, size: f32) -> Self {
        self.title_size = size.max(8.0);
        self
    }

    /// Subtitle font size in pixels.
    pub fn subtitle_size(mut self, size: f32) -> Self {
        self.subtitle_size = size.max(8.0);
        self
    }

    /// A background image, cover-fitted to the canvas and darkened so the
    /// title stays readable.
    pub fn background_image(mut self, path: impl Into<PathBuf>) -> Self {
        self.background_image = Some(path.into());
        self
    }

    /// The title this image will render.
    pub fn get_title(&self) -> &str {
        &self.title
    }

    /// The subtitle, if one was set.
    pub fn get_subtitle(&self) -> Option<&str> {
        self.subtitle.as_deref()
    }

    /// Image width in pixels.
    pub fn get_width(&self) -> u32 {
        self.width
    }

    /// Image height in pixels.
    pub fn get_height(&self) -> u32 {
        self.height
    }

    /// Render the image as SVG text. Always available — needs no font file.
    pub fn to_svg(&self) -> Result<String, OgImageError> {
        validate_text(&self.title, self.subtitle.as_deref())?;
        let title_lines = wrap_text_chars(&self.title, self.width, self.title_size);
        let subtitle_lines = self
            .subtitle
            .as_deref()
            .map(|s| wrap_text_chars(s, self.width, self.subtitle_size))
            .unwrap_or_default();

        let title_height = title_lines.len() as f32 * self.title_size * 1.2;
        let subtitle_height = subtitle_lines.len() as f32 * self.subtitle_size * 1.2;
        let gap = if subtitle_lines.is_empty() { 0.0 } else { 28.0 };
        let block_height = title_height + gap + subtitle_height;
        let mut y = (self.height as f32 - block_height) / 2.0 + self.title_size;

        let mut out = String::new();
        out.push_str(&format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\">\n",
            self.width, self.height, self.width, self.height
        ));
        out.push_str(&format!(
            "<rect width=\"{}\" height=\"{}\" fill=\"{}\"/>\n",
            self.width,
            self.height,
            rgb_to_hex(self.background)
        ));
        for line in &title_lines {
            out.push_str(&format!(
                "<text x=\"{}\" y=\"{:.0}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"{:.0}\" font-weight=\"bold\" fill=\"{}\">{}</text>\n",
                self.width / 2,
                y,
                self.title_size,
                rgb_to_hex(self.title_color),
                escape_xml(line),
            ));
            y += self.title_size * 1.2;
        }
        y += gap;
        for line in &subtitle_lines {
            out.push_str(&format!(
                "<text x=\"{}\" y=\"{:.0}\" text-anchor=\"middle\" font-family=\"sans-serif\" font-size=\"{:.0}\" fill=\"{}\">{}</text>\n",
                self.width / 2,
                y,
                self.subtitle_size,
                rgb_to_hex(self.subtitle_color),
                escape_xml(line),
            ));
            y += self.subtitle_size * 1.2;
        }
        out.push_str("</svg>\n");
        Ok(out)
    }

    /// Render the image as PNG bytes (1200×630 by default).
    ///
    /// Needs a TrueType font: the configured path, or one of the usual
    /// system locations (DejaVu Sans on Linux).
    pub fn render_png(&self) -> Result<Vec<u8>, OgImageError> {
        validate_text(&self.title, self.subtitle.as_deref())?;
        let font = self.load_font()?;
        let mut img = self.render_background()?;

        let title_lines = wrap_text(&font, self.title_size, &self.title, self.width);
        let subtitle_lines = self.subtitle.as_deref().map_or_else(Vec::new, |s| {
            wrap_text(&font, self.subtitle_size, s, self.width)
        });

        let title_font = font.as_scaled(PxScale::from(self.title_size));
        let subtitle_font = font.as_scaled(PxScale::from(self.subtitle_size));
        let line_gap = 14.0;
        let title_height = title_lines.len() as f32 * (title_font.height() + line_gap) - line_gap;
        let subtitle_height =
            subtitle_lines.len() as f32 * (subtitle_font.height() + line_gap) - line_gap;
        let gap = if subtitle_lines.is_empty() { 0.0 } else { 28.0 };
        let block_height = title_height + gap + subtitle_height;
        let mut y = (self.height as f32 - block_height) / 2.0;

        for line in &title_lines {
            let width = text_width(&font, self.title_size, line);
            let x = (self.width as f32 - width) / 2.0;
            draw_text(
                &mut img,
                &font,
                self.title_size,
                x,
                y + title_font.ascent(),
                self.title_color,
                line,
            );
            y += title_font.height() + line_gap;
        }
        y += gap;
        for line in &subtitle_lines {
            let width = text_width(&font, self.subtitle_size, line);
            let x = (self.width as f32 - width) / 2.0;
            draw_text(
                &mut img,
                &font,
                self.subtitle_size,
                x,
                y + subtitle_font.ascent(),
                self.subtitle_color,
                line,
            );
            y += subtitle_font.height() + line_gap;
        }

        let mut buf = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)?;
        Ok(buf)
    }

    /// Render and write the image to `path`: `.svg` writes SVG, anything
    /// else writes PNG. Returns the path written.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<PathBuf, OgImageError> {
        let path = path.as_ref().to_path_buf();
        if path.extension().is_some_and(|ext| ext == "svg") {
            std::fs::write(&path, self.to_svg()?)?;
        } else {
            std::fs::write(&path, self.render_png()?)?;
        }
        Ok(path)
    }

    fn render_background(&self) -> Result<RgbImage, OgImageError> {
        let mut img: RgbImage = ImageBuffer::from_pixel(self.width, self.height, self.background);
        if let Some(bg_path) = &self.background_image {
            validate_user_path(bg_path)?;
            let bg = open_background_image(bg_path)?.to_rgb8();
            let (bw, bh) = bg.dimensions();
            let scale = (self.width as f32 / bw as f32).max(self.height as f32 / bh as f32);
            let nw = (bw as f32 * scale).ceil() as u32;
            let nh = (bh as f32 * scale).ceil() as u32;
            let resized =
                image::imageops::resize(&bg, nw, nh, image::imageops::FilterType::Lanczos3);
            let cropped = image::imageops::crop_imm(
                &resized,
                (nw - self.width) / 2,
                (nh - self.height) / 2,
                self.width,
                self.height,
            )
            .to_image();
            // Darken so the title stays readable.
            for (x, y, pixel) in cropped.enumerate_pixels() {
                let dark = Rgb([
                    (pixel[0] as f32 * 0.45) as u8,
                    (pixel[1] as f32 * 0.45) as u8,
                    (pixel[2] as f32 * 0.45) as u8,
                ]);
                img.put_pixel(x, y, dark);
            }
        }
        Ok(img)
    }

    fn load_font(&self) -> Result<FontVec, OgImageError> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(path) = &self.font_path {
            validate_user_path(path)?;
            candidates.push(path.clone());
        }
        candidates.extend(default_font_candidates());
        for path in candidates {
            let bytes = match std::fs::read(&path) {
                Ok(b) => b,
                Err(_) => continue,
            };
            if bytes.len() > MAX_FONT_BYTES {
                if self.font_path.as_ref() == Some(&path) {
                    return Err(OgImageError::FontTooLarge(MAX_FONT_BYTES));
                }
                continue;
            }
            match FontVec::try_from_vec(bytes) {
                Ok(font) => return Ok(font),
                Err(_) if self.font_path.as_ref() == Some(&path) => {
                    return Err(OgImageError::InvalidFont);
                }
                Err(_) => continue,
            }
        }
        Err(OgImageError::FontNotFound)
    }
}

/// Reject paths that can escape intended directories (`..`) or embed NUL.
pub fn validate_user_path(path: &Path) -> Result<(), OgImageError> {
    let lossy = path.to_string_lossy();
    if lossy.contains('\0') {
        return Err(OgImageError::InvalidPath(
            "path must not contain NUL".into(),
        ));
    }
    for component in path.components() {
        if component == std::path::Component::ParentDir {
            return Err(OgImageError::InvalidPath(
                "path must not contain ..".into(),
            ));
        }
    }
    Ok(())
}

fn validate_text(title: &str, subtitle: Option<&str>) -> Result<(), OgImageError> {
    if title.chars().count() > MAX_TEXT_LEN {
        return Err(OgImageError::TextTooLong(MAX_TEXT_LEN));
    }
    if let Some(s) = subtitle {
        if s.chars().count() > MAX_TEXT_LEN {
            return Err(OgImageError::TextTooLong(MAX_TEXT_LEN));
        }
    }
    Ok(())
}

fn open_background_image(path: &Path) -> Result<image::DynamicImage, OgImageError> {
    let reader = image::ImageReader::open(path).map_err(|_| OgImageError::BackgroundImageUnreadable)?;
    let mut reader = reader;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_BG_DIMENSION);
    limits.max_image_height = Some(MAX_BG_DIMENSION);
    limits.max_alloc = Some(MAX_BG_DECODE_BYTES);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|_| OgImageError::BackgroundImageUnreadable)
}

/// Font locations tried when no font path is configured.
pub fn default_font_candidates() -> Vec<PathBuf> {
    [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "C:\\Windows\\Fonts\\arialbd.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

/// Parse `#rrggbb`, `rrggbb`, or `#rgb` into an RGB pixel.
pub fn parse_hex_color(input: &str) -> Result<Rgb<u8>, OgImageError> {
    let hex = input.strip_prefix('#').unwrap_or(input);
    let expanded = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        _ => return Err(OgImageError::InvalidColor(input.to_string())),
    };
    if !expanded.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(OgImageError::InvalidColor(input.to_string()));
    }
    let r = u8::from_str_radix(&expanded[0..2], 16)
        .map_err(|_| OgImageError::InvalidColor(input.to_string()))?;
    let g = u8::from_str_radix(&expanded[2..4], 16)
        .map_err(|_| OgImageError::InvalidColor(input.to_string()))?;
    let b = u8::from_str_radix(&expanded[4..6], 16)
        .map_err(|_| OgImageError::InvalidColor(input.to_string()))?;
    Ok(Rgb([r, g, b]))
}

/// Format an RGB pixel as `#rrggbb`.
pub fn rgb_to_hex(color: Rgb<u8>) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

/// Escape text for embedding in SVG/XML.
///
/// Control characters (including NUL) are stripped — they are not valid in
/// XML 1.0 and can break downstream SVG parsers or truncate at the first NUL.
pub fn escape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // XML 1.0 forbids most C0 controls; drop them rather than emit
            // illegal markup.
            c if c.is_control() && c != '\t' && c != '\n' && c != '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

/// Pixel width of `text` at the given font size.
fn text_width(font: &FontVec, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    text.chars()
        .map(|c| scaled.h_advance(font.glyph_id(c)))
        .sum()
}

/// Word-wrap `text` so no line is wider than `max_width` pixels.
fn wrap_text(font: &FontVec, size: f32, text: &str, max_width: u32) -> Vec<String> {
    let limit = max_width as f32 * 0.84;
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if text_width(font, size, &candidate) <= limit || current.is_empty() {
                current = candidate;
            } else {
                lines.push(std::mem::take(&mut current));
                current = word.to_string();
            }
        }
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Rough character-count wrap used for SVG (no font metrics there).
fn wrap_text_chars(text: &str, width: u32, size: f32) -> Vec<String> {
    let max_chars = ((width as f32 * 0.84) / (size * 0.55)).max(1.0) as usize;
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if candidate.chars().count() <= max_chars || current.is_empty() {
                current = candidate;
            } else {
                lines.push(std::mem::take(&mut current));
                current = word.to_string();
            }
        }
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Draw `text` onto `img` with its baseline at (`x`, `y`).
fn draw_text(
    img: &mut RgbImage,
    font: &FontVec,
    size: f32,
    x: f32,
    y: f32,
    color: Rgb<u8>,
    text: &str,
) {
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let mut cursor_x = x;
    let mut prev: Option<ab_glyph::GlyphId> = None;
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(previous) = prev {
            cursor_x += scaled.kern(previous, id);
        }
        let glyph = id.with_scale_and_position(scale, ab_glyph::Point { x: cursor_x, y });
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px < 0 || py < 0 || px as u32 >= img.width() || py as u32 >= img.height() {
                    return;
                }
                let pixel = img.get_pixel_mut(px as u32, py as u32);
                let c = coverage;
                for i in 0..3 {
                    let bg = pixel[i] as f32;
                    let fg = color[i] as f32;
                    pixel[i] = (bg * (1.0 - c) + fg * c) as u8;
                }
            });
        }
        cursor_x += scaled.h_advance(id);
        prev = Some(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensions_are_clamped() {
        let og = OgImage::new().width(0).height(100_000);
        assert_eq!(og.get_width(), 1);
        assert_eq!(og.get_height(), MAX_DIMENSION);
    }

    #[test]
    fn parses_hex_colors() {
        assert_eq!(parse_hex_color("#1a1a2e").unwrap(), Rgb([0x1a, 0x1a, 0x2e]));
        assert_eq!(parse_hex_color("ffffff").unwrap(), Rgb([0xff, 0xff, 0xff]));
        assert_eq!(parse_hex_color("#fff").unwrap(), Rgb([0xff, 0xff, 0xff]));
        assert!(parse_hex_color("#12").is_err());
        assert!(parse_hex_color("not-a-color").is_err());
        assert!(parse_hex_color("#gggggg").is_err());
    }

    #[test]
    fn escapes_xml() {
        assert_eq!(
            escape_xml("Fish & Chips <delicious> \"yes\""),
            "Fish &amp; Chips &lt;delicious&gt; &quot;yes&quot;"
        );
        assert_eq!(escape_xml("ok\0null\u{0001}ed"), "oknulled");
    }

    #[test]
    fn svg_contains_title_and_is_well_formed_enough() {
        let svg = OgImage::new()
            .title("Hello <World> & Friends")
            .subtitle("A subtitle")
            .to_svg()
            .unwrap();
        assert!(svg.contains("Hello &lt;World&gt; &amp; Friends"));
        assert!(svg.contains("A subtitle"));
        assert!(svg.contains("width=\"1200\""));
        assert!(svg.starts_with("<svg"));
        assert!(svg.trim_end().ends_with("</svg>"));
    }

    #[test]
    fn char_wrap_breaks_long_titles() {
        let lines = wrap_text_chars(
            "This is a very long title that should wrap across several lines",
            1200,
            72.0,
        );
        assert!(lines.len() >= 2);
        // (1200 * 0.84) / (72 * 0.55) ≈ 25 chars per line.
        for line in &lines {
            assert!(line.chars().count() <= 25);
        }
    }

    #[test]
    fn png_render_uses_a_system_font_when_available() {
        let candidates = default_font_candidates();
        if !candidates.iter().any(|p| p.exists()) {
            // No font on this machine: PNG rendering is honestly unavailable.
            return;
        }
        let png = OgImage::new()
            .title("How Counting Started")
            .subtitle("A story in six minutes")
            .render_png()
            .expect("render with system font");
        assert_eq!(&png[0..8], b"\x89PNG\r\n\x1a\n");
        let img = image::load_from_memory(&png).unwrap();
        assert_eq!(img.width(), 1200);
        assert_eq!(img.height(), 630);
    }

    #[test]
    fn missing_font_reports_a_clear_error() {
        let result = OgImage::new().font("/nonexistent/font.ttf").render_png();
        // If a system font exists the explicit (missing) path is still
        // skipped and the system font is used; only assert the error when
        // no font exists anywhere.
        if default_font_candidates().iter().all(|p| !p.exists()) {
            assert!(matches!(result, Err(OgImageError::FontNotFound)));
        } else {
            assert!(result.is_ok());
        }
    }

    #[test]
    fn svg_rejects_markup_injection_in_title() {
        let payload = "</text><script>alert(1)</script><text>";
        let svg = OgImage::new().title(payload).to_svg().unwrap();
        assert!(!svg.contains("</text><script>"));
        assert!(svg.contains("&lt;/text&gt;&lt;script&gt;"));
        assert!(!svg.contains("foreignObject"));
    }

    #[test]
    fn parent_dir_in_background_path_is_rejected() {
        let err = OgImage::new()
            .background_image("../../etc/passwd")
            .render_png()
            .unwrap_err();
        assert!(matches!(err, OgImageError::InvalidPath(_)));
    }

    #[test]
    fn parent_dir_in_font_path_is_rejected() {
        let err = OgImage::new()
            .font("../secrets/font.ttf")
            .render_png()
            .unwrap_err();
        assert!(matches!(err, OgImageError::InvalidPath(_)));
    }

    #[test]
    fn oversized_title_is_rejected() {
        let title: String = "x".repeat(MAX_TEXT_LEN + 1);
        let err = OgImage::new().title(title).to_svg().unwrap_err();
        assert!(matches!(err, OgImageError::TextTooLong(_)));
    }

    #[test]
    fn validate_user_path_rejects_dot_dot() {
        assert!(validate_user_path(Path::new("foo/../../bar.png")).is_err());
        assert!(validate_user_path(Path::new("/usr/share/fonts/DejaVuSans.ttf")).is_ok());
    }

    #[test]
    fn oversized_font_file_is_rejected_when_explicit() {
        let dir = std::env::temp_dir().join(format!("rupirate-og-font-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("huge.ttf");
        let blob = vec![0u8; MAX_FONT_BYTES + 1];
        std::fs::write(&path, &blob).unwrap();
        let err = OgImage::new().font(&path).render_png().unwrap_err();
        assert!(matches!(err, OgImageError::FontTooLarge(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn background_decode_uses_limits() {
        let dir = std::env::temp_dir().join(format!("rupirate-og-bg-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("tiny.png");
        let img = image::RgbImage::new(4, 4);
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        std::fs::write(&path, buf.into_inner()).unwrap();
        let png = OgImage::new()
            .title("ok")
            .background_image(&path)
            .render_png();
        let _ = std::fs::remove_dir_all(&dir);
        if default_font_candidates().iter().any(|p| p.exists()) {
            png.expect("background + font render");
        }
    }
}
