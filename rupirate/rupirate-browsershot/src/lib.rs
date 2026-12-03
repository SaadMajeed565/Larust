//! Headless-Chrome screenshots and PDFs via the Chrome CLI.
//!
//! Mirrors the idea of Spatie's Browsershot: a fluent builder that shells
//! out to a headless Chrome binary. The binary path is configurable, so the
//! crate works with `google-chrome`, `chromium`, or any Chromium-compatible
//! binary. Everything that does not need Chrome — command construction and
//! error handling — is fully testable without the tool installed.
//!
//! ```rust
//! use rupirate_browsershot::Browsershot;
//!
//! let shot = Browsershot::url("https://example.com")
//!     .window_size(1280, 800)
//!     .chrome_binary("google-chrome");
//! // let path = shot.screenshot("example.png").unwrap();
//! ```

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use thiserror::Error;

/// Default wall-clock budget for a Chrome run when the caller did not set
/// [`Browsershot::timeout_ms`]. Chrome's own `--timeout` flag is not enough:
/// a hung binary can sit forever without it.
const DEFAULT_PROCESS_TIMEOUT_MS: u64 = 60_000;

/// Errors that can occur while driving headless Chrome.
#[derive(Debug, Error)]
pub enum BrowsershotError {
    /// The configured Chrome binary could not be found or started.
    #[error("chrome binary not found or not executable: {0}")]
    BinaryNotFound(String),
    /// Chrome ran but exited with a non-zero status.
    #[error("chrome exited with status {status}: {stderr}")]
    CommandFailed {
        /// The process exit status.
        status: std::process::ExitStatus,
        /// Anything Chrome wrote to stderr.
        stderr: String,
    },
    /// Chrome did not finish within the configured wall-clock budget.
    #[error("chrome timed out after {timeout_ms}ms")]
    TimedOut {
        /// The wall-clock budget that expired.
        timeout_ms: u64,
    },
    /// A plain I/O error (e.g. the output path is not writable).
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// What kind of output to produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    /// A PNG screenshot (`--screenshot`).
    Screenshot,
    /// A PDF (`--print-to-pdf`).
    Pdf,
}

/// Fluent builder for a headless-Chrome capture.
#[derive(Debug, Clone)]
pub struct Browsershot {
    url: String,
    chrome_binary: String,
    window_width: u32,
    window_height: u32,
    timeout_ms: Option<u64>,
    device_scale_factor: Option<f64>,
    hide_scrollbars: bool,
    extra_args: Vec<String>,
}

impl Browsershot {
    /// Capture the page at `url`.
    pub fn url(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            chrome_binary: default_chrome_binary().to_string(),
            window_width: 1280,
            window_height: 800,
            timeout_ms: None,
            device_scale_factor: None,
            hide_scrollbars: false,
            extra_args: Vec::new(),
        }
    }

    /// Capture raw HTML as a page instead of fetching a URL.
    pub fn html(html: impl Into<String>) -> Self {
        let encoded = urlencode(&html.into());
        Self::url(format!("data:text/html;charset=utf-8,{encoded}"))
    }

    /// Override the Chrome binary (default: `google-chrome`).
    pub fn chrome_binary(mut self, binary: impl Into<String>) -> Self {
        self.chrome_binary = binary.into();
        self
    }

    /// Viewport size in CSS pixels.
    pub fn window_size(mut self, width: u32, height: u32) -> Self {
        self.window_width = width;
        self.window_height = height;
        self
    }

    /// Give up if the page has not loaded within `timeout_ms` milliseconds.
    pub fn timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = Some(timeout_ms);
        self
    }

    /// Device scale factor, e.g. `2.0` for a retina screenshot.
    pub fn device_scale_factor(mut self, factor: f64) -> Self {
        self.device_scale_factor = Some(factor);
        self
    }

    /// Hide scrollbars in the capture.
    pub fn hide_scrollbars(mut self) -> Self {
        self.hide_scrollbars = true;
        self
    }

    /// Pass an extra raw argument to Chrome, e.g. `--no-sandbox`.
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.extra_args.push(arg.into());
        self
    }

    /// The full argument list that will be passed to Chrome (excluding the
    /// binary itself). Exposed so callers and tests can inspect it.
    pub fn command_args(&self, kind: OutputKind, output: &Path) -> Vec<String> {
        let mut args = vec![
            "--headless".to_string(),
            "--disable-gpu".to_string(),
            format!("--window-size={},{}", self.window_width, self.window_height),
        ];
        if let Some(factor) = self.device_scale_factor {
            args.push(format!("--force-device-scale-factor={factor}"));
        }
        if self.hide_scrollbars {
            args.push("--hide-scrollbars".to_string());
        }
        if let Some(timeout) = self.timeout_ms {
            args.push(format!("--timeout={timeout}"));
        }
        args.extend(self.extra_args.iter().cloned());
        match kind {
            OutputKind::Screenshot => {
                args.push(format!("--screenshot={}", output.display()));
            }
            OutputKind::Pdf => {
                args.push(format!("--print-to-pdf={}", output.display()));
            }
        }
        // `--` ends flag parsing: a URL starting with `--` is then
        // treated as a positional argument, never as a Chrome flag.
        args.push("--".to_string());
        args.push(self.url.clone());
        args
    }

    /// Take a PNG screenshot, writing it to `output`.
    pub fn screenshot(&self, output: impl AsRef<Path>) -> Result<PathBuf, BrowsershotError> {
        self.run(OutputKind::Screenshot, output.as_ref())
    }

    /// Render the page to a PDF, writing it to `output`.
    pub fn pdf(&self, output: impl AsRef<Path>) -> Result<PathBuf, BrowsershotError> {
        self.run(OutputKind::Pdf, output.as_ref())
    }

    /// Dump the rendered DOM as HTML and return it as a string.
    pub fn body_html(&self) -> Result<String, BrowsershotError> {
        let args = vec![
            "--headless".to_string(),
            "--disable-gpu".to_string(),
            "--dump-dom".to_string(),
            // `--` ends flag parsing: a URL starting with `--` is then
            // treated as a positional argument, never as a Chrome flag.
            "--".to_string(),
            self.url.clone(),
        ];
        let output = self.execute(args)?;
        if !output.status.success() {
            return Err(BrowsershotError::CommandFailed {
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        String::from_utf8(output.stdout).map_err(|e| BrowsershotError::CommandFailed {
            status: output.status,
            stderr: format!("chrome returned non-UTF-8 output: {e}"),
        })
    }

    fn run(&self, kind: OutputKind, output: &Path) -> Result<PathBuf, BrowsershotError> {
        let args = self.command_args(kind, output);
        let result = self.execute(args)?;
        if !result.status.success() {
            return Err(BrowsershotError::CommandFailed {
                status: result.status,
                stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
            });
        }
        Ok(output.to_path_buf())
    }

    fn process_timeout_ms(&self) -> u64 {
        self.timeout_ms.unwrap_or(DEFAULT_PROCESS_TIMEOUT_MS)
    }

    fn execute(&self, args: Vec<String>) -> Result<std::process::Output, BrowsershotError> {
        let mut child = Command::new(&self.chrome_binary)
            .args(&args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => {
                    BrowsershotError::BinaryNotFound(self.chrome_binary.clone())
                }
                _ => BrowsershotError::Io(e),
            })?;

        let timeout_ms = self.process_timeout_ms();
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        loop {
            match child.try_wait() {
                Ok(Some(_status)) => {
                    let mut stdout = Vec::new();
                    let mut stderr = Vec::new();
                    if let Some(mut out) = child.stdout.take() {
                        out.read_to_end(&mut stdout)?;
                    }
                    if let Some(mut err) = child.stderr.take() {
                        err.read_to_end(&mut stderr)?;
                    }
                    let status = child.wait()?;
                    return Ok(std::process::Output {
                        status,
                        stdout,
                        stderr,
                    });
                }
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(BrowsershotError::TimedOut { timeout_ms });
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(e) => return Err(BrowsershotError::Io(e)),
            }
        }
    }
}

/// The default Chrome binary name for this platform.
pub fn default_chrome_binary() -> &'static str {
    if cfg!(target_os = "macos") {
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    } else {
        "google-chrome"
    }
}

/// Percent-encode a string for use in a `data:` URL (RFC 3986 unreserved
/// characters are left alone).
fn urlencode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshot_args_include_window_and_output() {
        let args = Browsershot::url("https://example.com")
            .window_size(800, 600)
            .command_args(OutputKind::Screenshot, Path::new("/tmp/out.png"));
        assert!(args.contains(&"--headless".to_string()));
        assert!(args.contains(&"--window-size=800,600".to_string()));
        assert!(args.contains(&"--screenshot=/tmp/out.png".to_string()));
        assert_eq!(args.last().unwrap(), "https://example.com");
    }

    #[test]
    fn pdf_args_use_print_to_pdf() {
        let args = Browsershot::url("https://example.com")
            .command_args(OutputKind::Pdf, Path::new("/tmp/out.pdf"));
        assert!(args.contains(&"--print-to-pdf=/tmp/out.pdf".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--screenshot")));
    }

    #[test]
    fn extra_args_and_options_are_included() {
        let args = Browsershot::url("https://example.com")
            .hide_scrollbars()
            .device_scale_factor(2.0)
            .timeout_ms(5000)
            .arg("--no-sandbox")
            .command_args(OutputKind::Screenshot, Path::new("/tmp/o.png"));
        assert!(args.contains(&"--hide-scrollbars".to_string()));
        assert!(args.contains(&"--force-device-scale-factor=2".to_string()));
        assert!(args.contains(&"--timeout=5000".to_string()));
        assert!(args.contains(&"--no-sandbox".to_string()));
    }

    #[test]
    fn html_source_becomes_a_data_url() {
        let shot = Browsershot::html("<h1>Hi</h1>");
        assert!(shot.url.starts_with("data:text/html"));
        assert!(shot.url.contains("%3Ch1%3E"));
    }

    #[test]
    fn missing_binary_reports_binary_not_found() {
        let err = Browsershot::url("https://example.com")
            .chrome_binary("definitely-not-a-real-chrome-binary-xyz")
            .screenshot("/tmp/never.png")
            .unwrap_err();
        assert!(matches!(err, BrowsershotError::BinaryNotFound(_)));
    }

    #[test]
    fn leading_dash_url_is_separated_from_chrome_flags() {
        // L7 (QA): a URL starting with `--` would otherwise be parsed
        // by Chrome as a flag. A `--` separator must come immediately
        // before the URL in every arg list that carries it.
        let args = Browsershot::url("--evil-flag")
            .command_args(OutputKind::Screenshot, Path::new("/tmp/out.png"));
        let url_pos = args.iter().position(|a| a == "--evil-flag").unwrap();
        assert_eq!(args[url_pos - 1], "--", "args: {args:?}");
        assert_eq!(args.last().unwrap(), "--evil-flag");
    }

    #[test]
    fn hung_binary_is_killed_by_process_timeout() {
        // A stub "chrome" that ignores every flag and sleeps past the
        // budget must surface TimedOut — otherwise screenshot()/pdf()
        // hang forever on a wedged browser.
        let script = std::env::temp_dir().join(format!(
            "browsershot-hang-{}.sh",
            std::process::id()
        ));
        std::fs::write(&script, "#!/bin/sh\nexec sleep 30\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&script).unwrap().permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&script, perms).unwrap();
        }
        let err = Browsershot::url("https://example.com")
            .chrome_binary(script.to_string_lossy())
            .timeout_ms(300)
            .screenshot("/tmp/never-browsershot-timeout.png")
            .unwrap_err();
        let _ = std::fs::remove_file(&script);
        assert!(
            matches!(err, BrowsershotError::TimedOut { timeout_ms: 300 }),
            "got {err:?}"
        );
    }
}
