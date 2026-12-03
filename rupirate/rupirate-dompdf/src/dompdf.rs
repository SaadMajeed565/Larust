//! The `Dompdf` service: HTML in, PDF bytes out.
//!
//! Rendering uses [printpdf](https://crates.io/crates/printpdf)'s HTML
//! engine (kuchiki + fontconfig), so PDFs render with no browser and no
//! Chrome — the difference from Spatie's PDF package, which drives
//! headless Chrome.
//!
//! `Dompdf` is a stateless factory (the provider registers one). Each
//! `load_html` / `load_view` call returns a fresh [`Document`], so two
//! requests never share a document's state:
//!
//! ```ignore
//! let pdf = app.resolve::<Dompdf>().await;
//! let mut document = pdf.load_html("<h1>Invoice</h1><p>Thank you.</p>");
//! let bytes = document.render()?;
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use laravel::http::Response;
use printpdf::{GeneratePdfOptions, PdfDocument as PrintPdfDocument, PdfSaveOptions};
use serde::Serialize;

use crate::config::DompdfConfig;
use crate::paper::{Orientation, PaperSize};

/// The PDF factory, registered as a singleton by the provider.
pub struct Dompdf {
    config: DompdfConfig,
}

impl Dompdf {
    pub fn new(config: DompdfConfig) -> Self {
        Self { config }
    }

    /// The package's configuration.
    pub fn config(&self) -> &DompdfConfig {
        &self.config
    }

    /// Load HTML into a fresh document.
    pub fn load_html(&self, html: impl Into<String>) -> Document {
        Document::new(self.config.clone(), html.into())
    }

    /// Render a MiniJinja view with `data` and load the resulting HTML
    /// into a fresh document. Needs an application context (a handler, a
    /// command, or a test), because views resolve through the container.
    pub fn load_view<T: Serialize>(&self, name: &str, data: T) -> laravel::Result<Document> {
        let html = laravel::view(name, data).render()?.into_string();
        Ok(Document::new(self.config.clone(), html))
    }
}

/// One PDF document being built, in the spirit of barryvdh/laravel-dompdf.
pub struct Document {
    config: DompdfConfig,
    html: String,
    paper: PaperSize,
    orientation: Orientation,
    font_embedding: bool,
    warnings: Vec<String>,
}

impl Document {
    fn new(config: DompdfConfig, html: String) -> Self {
        let paper = PaperSize::from_name(&config.paper).unwrap_or(PaperSize::A4);
        let orientation = Orientation::from_name(&config.orientation);
        let font_embedding = config.font_embedding;
        Self {
            config,
            html,
            paper,
            orientation,
            font_embedding,
            warnings: Vec::new(),
        }
    }

    /// Replace the document's HTML.
    pub fn load_html(&mut self, html: impl Into<String>) -> &mut Self {
        self.html = html.into();
        self
    }

    /// Set the paper size and orientation for the next render.
    pub fn set_paper(&mut self, paper: PaperSize, orientation: Orientation) -> &mut Self {
        self.paper = paper;
        self.orientation = orientation;
        self
    }

    /// Set the paper size and orientation by name (`a4`, `landscape`, ...).
    /// Unknown names keep the current values.
    pub fn set_paper_by_name(&mut self, paper: &str, orientation: &str) -> &mut Self {
        if let Some(paper) = PaperSize::from_name(paper) {
            self.paper = paper;
        }
        self.orientation = Orientation::from_name(orientation);
        self
    }

    /// Whether to embed fonts in the PDF.
    pub fn set_font_embedding(&mut self, embed: bool) -> &mut Self {
        self.font_embedding = embed;
        self
    }

    /// Render the loaded HTML to PDF bytes. Returns an error when
    /// printpdf cannot render the HTML.
    pub fn render(&mut self) -> laravel::Result<Vec<u8>> {
        let html = self.apply_default_font(&self.html.clone());
        let (width, height) = self
            .orientation
            .apply(self.paper.dimensions_mm().0, self.paper.dimensions_mm().1);
        let options = GeneratePdfOptions {
            font_embedding: Some(self.font_embedding),
            page_width: Some(width),
            page_height: Some(height),
            ..Default::default()
        };

        let mut print_warnings = Vec::new();
        let document = PrintPdfDocument::from_html(
            &html,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &options,
            &mut print_warnings,
        )
        .map_err(laravel::Error::msg)?;
        self.warnings = print_warnings
            .iter()
            .map(|warning| format!("{warning:?}"))
            .collect();

        let mut save_warnings = Vec::new();
        let bytes = document.save(&PdfSaveOptions::default(), &mut save_warnings);
        self.warnings
            .extend(save_warnings.iter().map(|warning| format!("{warning:?}")));
        Ok(bytes)
    }

    /// Render and write the PDF to `path`, creating parent directories.
    pub fn save(&mut self, path: impl AsRef<Path>) -> laravel::Result<()> {
        let bytes = self.render()?;
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, bytes)?;
        Ok(())
    }

    /// Render and respond with the PDF as a download (`Content-Disposition:
    /// attachment`).
    pub fn download(&mut self, filename: &str) -> laravel::Result<Response> {
        let bytes = self.render()?;
        Ok(Response::new(bytes)
            .with_header("content-type", "application/pdf")
            .with_header(
                "content-disposition",
                format!("attachment; filename=\"{filename}\""),
            ))
    }

    /// Render and respond with the PDF inline, for the browser's PDF viewer.
    pub fn stream(&mut self, filename: &str) -> laravel::Result<Response> {
        let bytes = self.render()?;
        Ok(Response::new(bytes)
            .with_header("content-type", "application/pdf")
            .with_header(
                "content-disposition",
                format!("inline; filename=\"{filename}\""),
            ))
    }

    /// Warnings printpdf reported for the last render (unparsable CSS,
    /// missing images, ...). Empty when nothing was rendered yet.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Apply the configured default font as a `body` font-family rule.
    /// The rule is inserted before any author styles, so an author's own
    /// `body` font-family wins; without a configured font the HTML is
    /// returned unchanged.
    fn apply_default_font(&self, html: &str) -> String {
        let font = self.config.default_font.trim();
        if font.is_empty() {
            return html.to_owned();
        }
        let style = format!("<style>body {{ font-family: '{font}'; }}</style>");
        match html.find("<head>") {
            Some(index) => {
                let at = index + "<head>".len();
                let mut out = String::with_capacity(html.len() + style.len());
                out.push_str(&html[..at]);
                out.push_str(&style);
                out.push_str(&html[at..]);
                out
            }
            None => format!("{style}{html}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> DompdfConfig {
        DompdfConfig {
            paper: "a4".to_owned(),
            orientation: "portrait".to_owned(),
            default_font: String::new(),
            font_embedding: true,
        }
    }

    #[test]
    fn default_font_is_injected_after_head() {
        let mut cfg = config();
        cfg.default_font = "Noto Sans".to_owned();
        let document = Document::new(
            cfg,
            "<html><head><title>t</title></head><body>Hi</body></html>".to_owned(),
        );
        let out = document.apply_default_font(&document.html);
        assert!(out.contains("<head><style>body { font-family: 'Noto Sans'; }</style>"));
    }

    #[test]
    fn default_font_is_prepended_without_head() {
        let mut cfg = config();
        cfg.default_font = "Noto Sans".to_owned();
        let document = Document::new(cfg, "<p>Hi</p>".to_owned());
        let out = document.apply_default_font(&document.html);
        assert!(out.starts_with("<style>body { font-family: 'Noto Sans'; }</style>"));
    }

    #[test]
    fn empty_default_font_leaves_html_alone() {
        let document = Document::new(config(), "<p>Hi</p>".to_owned());
        assert_eq!(document.apply_default_font(&document.html), "<p>Hi</p>");
    }
}
