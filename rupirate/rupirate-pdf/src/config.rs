use laravel::config::Section;

/// Configuration for the pdf package.
#[derive(Clone, Section)]
pub struct PdfConfig {
    /// Path to the headless Chrome/Chromium binary.
    /// (`chromium`, `google-chrome`, or an absolute path.)
    #[env("PDF_CHROME_PATH", default = "chromium")]
    pub chrome_path: String,
    /// Default paper size (`A4`, `Letter`, `Legal`, `A3`, `A5`).
    #[env("PDF_PAPER_SIZE", default = "A4")]
    pub paper_size: String,
    /// Default orientation.
    #[env("PDF_LANDSCAPE", default = false)]
    pub landscape: bool,
    /// Seconds before a render is killed.
    #[env("PDF_TIMEOUT_SECS", default = 30)]
    pub timeout_secs: u64,
    /// Milliseconds of virtual time Chrome waits for JS/network to settle.
    #[env("PDF_VIRTUAL_TIME_BUDGET_MS", default = 5000)]
    pub virtual_time_budget_ms: u64,
}
