use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::config::PdfConfig;

/// Errors PDF rendering can return.
#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("headless browser not found at {0:?}; install Chromium/Chrome or set PDF_CHROME_PATH")]
    BrowserNotFound(String),
    #[error("browser render timed out after {0}s")]
    Timeout(u64),
    #[error("browser exited with {status}: {stderr}")]
    CommandFailed { status: String, stderr: String },
    #[error("unknown paper size {0:?}; use one of A3, A4, A5, Legal, Letter, Tabloid")]
    InvalidPaperSize(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Paper sizes the builder accepts.
pub const PAPER_SIZES: &[&str] = &["A3", "A4", "A5", "Legal", "Letter", "Tabloid"];

/// What to render: raw HTML or a URL.
#[derive(Clone, Debug)]
pub enum PdfSource {
    /// Raw HTML, written to a temp file and rendered via `file://`.
    Html(String),
    /// A URL (http(s) or file://) rendered as-is.
    Url(String),
}

/// Page margins in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Margins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Margins {
    /// Equal margins on all sides.
    pub fn all(mm: f32) -> Self {
        Self {
            top: mm,
            right: mm,
            bottom: mm,
            left: mm,
        }
    }
}

/// The rendering service, configured from [`PdfConfig`].
///
/// Inject it into a handler or command, then build a [`Pdf`] from HTML or
/// a URL:
///
/// ```ignore
/// let bytes = renderer.html("<h1>Invoice</h1>").paper_size("A4").bytes().await?;
/// ```
#[derive(Clone, Debug)]
pub struct PdfRenderer {
    chrome_path: String,
    paper_size: String,
    landscape: bool,
    timeout_secs: u64,
    virtual_time_budget_ms: u64,
}

impl PdfRenderer {
    /// Build from the package config section.
    pub fn new(config: &PdfConfig) -> Self {
        Self {
            chrome_path: config.chrome_path.clone(),
            paper_size: config.paper_size.clone(),
            landscape: config.landscape,
            timeout_secs: config.timeout_secs,
            virtual_time_budget_ms: config.virtual_time_budget_ms,
        }
    }

    /// Defaults: `chromium` on PATH, A4, portrait, 30s timeout.
    pub fn from_defaults() -> Self {
        Self {
            chrome_path: "chromium".to_string(),
            paper_size: "A4".to_string(),
            landscape: false,
            timeout_secs: 30,
            virtual_time_budget_ms: 5000,
        }
    }

    /// Start a PDF from raw HTML.
    pub fn html(&self, html: impl Into<String>) -> Pdf {
        Pdf::from_source(PdfSource::Html(html.into()), self)
    }

    /// Start a PDF from a URL.
    pub fn url(&self, url: impl Into<String>) -> Pdf {
        Pdf::from_source(PdfSource::Url(url.into()), self)
    }

    /// The configured browser binary.
    pub fn chrome_path(&self) -> &str {
        &self.chrome_path
    }

    /// The configured default paper size.
    pub fn paper_size(&self) -> &str {
        &self.paper_size
    }
}

/// One PDF render: source + options, built fluently, executed with
/// [`Pdf::bytes`] or [`Pdf::save`].
#[derive(Clone, Debug)]
pub struct Pdf {
    source: PdfSource,
    chrome_path: String,
    paper_size: String,
    landscape: bool,
    margins: Option<Margins>,
    header_html: Option<String>,
    footer_html: Option<String>,
    scale: f32,
    timeout_secs: u64,
    virtual_time_budget_ms: u64,
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

impl Pdf {
    fn from_source(source: PdfSource, renderer: &PdfRenderer) -> Self {
        Self {
            source,
            chrome_path: renderer.chrome_path.clone(),
            paper_size: renderer.paper_size.clone(),
            landscape: renderer.landscape,
            margins: None,
            header_html: None,
            footer_html: None,
            scale: 1.0,
            timeout_secs: renderer.timeout_secs,
            virtual_time_budget_ms: renderer.virtual_time_budget_ms,
        }
    }

    /// Start a PDF from raw HTML with default settings (no framework needed).
    pub fn from_html(html: impl Into<String>) -> Self {
        PdfRenderer::from_defaults().html(html)
    }

    /// Start a PDF from a URL with default settings (no framework needed).
    pub fn from_url(url: impl Into<String>) -> Self {
        PdfRenderer::from_defaults().url(url)
    }

    /// The source being rendered.
    pub fn source(&self) -> &PdfSource {
        &self.source
    }

    /// Paper size: one of `A3`, `A4`, `A5`, `Legal`, `Letter`, `Tabloid`.
    pub fn paper_size(mut self, size: impl Into<String>) -> Self {
        self.paper_size = size.into();
        self
    }

    /// Landscape orientation.
    pub fn landscape(mut self, landscape: bool) -> Self {
        self.landscape = landscape;
        self
    }

    /// Page margins in millimetres.
    pub fn margins(mut self, margins: Margins) -> Self {
        self.margins = Some(margins);
        self
    }

    /// HTML rendered at the top of every page.
    pub fn header_html(mut self, html: impl Into<String>) -> Self {
        self.header_html = Some(html.into());
        self
    }

    /// HTML rendered at the bottom of every page.
    pub fn footer_html(mut self, html: impl Into<String>) -> Self {
        self.footer_html = Some(html.into());
        self
    }

    /// Page scale (1.0 = 100%).
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Seconds before the render is killed.
    pub fn timeout_secs(mut self, secs: u64) -> Self {
        self.timeout_secs = secs;
        self
    }

    /// The browser binary to shell out to.
    pub fn chrome_path(mut self, path: impl Into<String>) -> Self {
        self.chrome_path = path.into();
        self
    }

    /// Whether `size` is a paper size this package knows.
    pub fn is_valid_paper_size(size: &str) -> bool {
        PAPER_SIZES.contains(&size)
    }

    /// Options set on this builder that the plain Chrome CLI cannot
    /// express. The CLI renderer uses Chrome's own defaults for these
    /// (Letter, default margins, portrait, no custom header/footer);
    /// a CDP-based renderer would apply them.
    pub fn unsupported_options(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.paper_size != "A4" {
            out.push("paper_size");
        }
        if self.landscape {
            out.push("landscape");
        }
        if self.margins.is_some() {
            out.push("margins");
        }
        if self.header_html.is_some() {
            out.push("header_html");
        }
        if self.footer_html.is_some() {
            out.push("footer_html");
        }
        if self.scale != 1.0 {
            out.push("scale");
        }
        out
    }

    /// The exact command line the renderer will run, as argv (binary
    /// first). Pure — useful for logging and tests.
    pub fn command_args(&self, output: &Path, source_url: &str) -> Vec<String> {
        vec![
            self.chrome_path.clone(),
            "--headless=new".to_string(),
            "--disable-gpu".to_string(),
            "--no-sandbox".to_string(),
            format!("--print-to-pdf={}", output.display()),
            "--no-pdf-header-footer".to_string(),
            format!("--virtual-time-budget={}", self.virtual_time_budget_ms),
            // `--` ends flag parsing: a URL starting with `--` is then
            // treated as a positional argument, never as a Chrome flag.
            "--".to_string(),
            source_url.to_string(),
        ]
    }

    /// Render the PDF and return its bytes.
    pub async fn bytes(&self) -> Result<Vec<u8>, PdfError> {
        if !Self::is_valid_paper_size(&self.paper_size) {
            return Err(PdfError::InvalidPaperSize(self.paper_size.clone()));
        }
        let (source_url, temp_html) = self.prepare_source().await?;
        let output = temp_path("pdf");
        let args = self.command_args(&output, &source_url);
        let result = self.run_browser(&args).await;
        if let Some(path) = temp_html {
            let _ = tokio::fs::remove_file(path).await;
        }
        result?;
        let bytes = tokio::fs::read(&output).await?;
        let _ = tokio::fs::remove_file(&output).await;
        Ok(bytes)
    }

    /// Render the PDF and write it to `path`. Returns the path written.
    pub async fn save(&self, path: impl AsRef<Path>) -> Result<PathBuf, PdfError> {
        let bytes = self.bytes().await?;
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                tokio::fs::create_dir_all(parent).await?;
            }
        }
        tokio::fs::write(&path, bytes).await?;
        Ok(path)
    }

    /// Write an HTML source to a temp file and return its `file://` URL
    /// plus the temp path (for cleanup). URL sources pass through.
    async fn prepare_source(&self) -> Result<(String, Option<PathBuf>), PdfError> {
        match &self.source {
            PdfSource::Url(url) => Ok((url.clone(), None)),
            PdfSource::Html(html) => {
                let path = temp_path("html");
                tokio::fs::write(&path, html).await?;
                Ok((format!("file://{}", path.display()), Some(path)))
            }
        }
    }

    async fn run_browser(&self, args: &[String]) -> Result<(), PdfError> {
        let mut child = match tokio::process::Command::new(&args[0])
            .args(&args[1..])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(child) => child,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(PdfError::BrowserNotFound(self.chrome_path.clone()));
            }
            Err(e) => return Err(PdfError::Io(e)),
        };
        let mut stderr = child.stderr.take();
        let timeout = Duration::from_secs(self.timeout_secs.max(1));
        match tokio::time::timeout(timeout, child.wait()).await {
            Ok(Ok(status)) => {
                let stderr_text = match stderr.as_mut() {
                    Some(stderr) => {
                        let mut text = String::new();
                        use tokio::io::AsyncReadExt;
                        let _ = stderr.read_to_string(&mut text).await;
                        text
                    }
                    None => String::new(),
                };
                if status.success() {
                    Ok(())
                } else {
                    Err(PdfError::CommandFailed {
                        status: status.to_string(),
                        stderr: stderr_text,
                    })
                }
            }
            Ok(Err(e)) => Err(PdfError::Io(e)),
            Err(_) => {
                let _ = child.kill().await;
                // Reap the child so a timed-out Chrome does not linger as
                // a zombie until the next wait somewhere else.
                let _ = child.wait().await;
                Err(PdfError::Timeout(self.timeout_secs))
            }
        }
    }
}

fn temp_path(ext: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("rupirate-pdf-{}-{n}.{ext}", nanos))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paper_sizes_validate() {
        assert!(Pdf::is_valid_paper_size("A4"));
        assert!(Pdf::is_valid_paper_size("Letter"));
        assert!(!Pdf::is_valid_paper_size("A6"));
        assert!(!Pdf::is_valid_paper_size("a4"));
    }

    #[test]
    fn command_args_include_the_cli_flags() {
        let pdf = Pdf::from_html("<h1>Hi</h1>");
        let args = pdf.command_args(Path::new("/tmp/out.pdf"), "file:///tmp/in.html");
        assert_eq!(args[0], "chromium");
        assert!(args.contains(&"--headless=new".to_string()));
        assert!(args.contains(&"--print-to-pdf=/tmp/out.pdf".to_string()));
        assert!(args.contains(&"--no-pdf-header-footer".to_string()));
        assert!(args.contains(&"--virtual-time-budget=5000".to_string()));
        assert_eq!(args.last().unwrap(), "file:///tmp/in.html");
    }

    #[test]
    fn unsupported_options_lists_cli_gaps() {
        let plain = Pdf::from_html("x");
        assert!(plain.unsupported_options().is_empty());
        let fancy = Pdf::from_html("x")
            .paper_size("Letter")
            .landscape(true)
            .margins(Margins::all(10.0))
            .header_html("<b>head</b>")
            .scale(0.9);
        let unsupported = fancy.unsupported_options();
        for option in ["paper_size", "landscape", "margins", "header_html", "scale"] {
            assert!(unsupported.contains(&option), "{option} missing");
        }
    }

    #[tokio::test]
    async fn missing_browser_reports_a_clear_error() {
        let pdf = Pdf::from_html("<h1>Hi</h1>").chrome_path("/nonexistent/chromium-xyz");
        let err = pdf.bytes().await.unwrap_err();
        assert!(matches!(err, PdfError::BrowserNotFound(_)));
        assert!(err.to_string().contains("/nonexistent/chromium-xyz"));
    }

    #[tokio::test]
    async fn invalid_paper_size_fails_before_spawning() {
        let pdf = Pdf::from_html("<h1>Hi</h1>").paper_size("A6");
        let err = pdf.bytes().await.unwrap_err();
        assert!(matches!(err, PdfError::InvalidPaperSize(_)));
    }

    #[test]
    fn leading_dash_url_is_separated_from_chrome_flags() {
        // L7 (QA): a URL starting with `--` would otherwise be parsed
        // by Chrome as a flag. A `--` separator must come immediately
        // before the source URL.
        let pdf = Pdf::from_url("--evil-flag");
        let args = pdf.command_args(Path::new("/tmp/out.pdf"), "--evil-flag");
        let url_pos = args.iter().position(|a| a == "--evil-flag").unwrap();
        assert_eq!(args[url_pos - 1], "--", "args: {args:?}");
        assert_eq!(args.last().unwrap(), "--evil-flag");
    }
}
