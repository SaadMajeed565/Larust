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
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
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
    /// The target URL uses a blocked scheme or points at a private/metadata host.
    #[error("unsafe navigation target: {0}")]
    UnsafeNavigationTarget(String),
    /// The output path escapes the configured confinement directory.
    #[error("output path escapes confinement base {:?}: {:?}", .base, .path)]
    OutputPathEscape {
        /// Directory outputs must stay under.
        base: PathBuf,
        /// Path the caller requested.
        path: PathBuf,
    },
    /// The output path uses `..` or is otherwise not allowed under strict mode.
    #[error("output path is not allowed: {0}")]
    DisallowedOutputPath(String),
    /// An extra Chrome argument would break CLI parsing or override capture flags.
    #[error("disallowed chrome argument: {0}")]
    DisallowedChromeArgument(String),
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
    from_html: bool,
    html_raw: Option<String>,
    chrome_binary: String,
    window_width: u32,
    window_height: u32,
    timeout_ms: Option<u64>,
    device_scale_factor: Option<f64>,
    hide_scrollbars: bool,
    extra_args: Vec<String>,
    allow_private_network: bool,
    allow_file_urls: bool,
    strict_output_paths: bool,
    output_confine_to: Option<PathBuf>,
}

impl Browsershot {
    /// Capture the page at `url`.
    pub fn url(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            from_html: false,
            html_raw: None,
            chrome_binary: default_chrome_binary().to_string(),
            window_width: 1280,
            window_height: 800,
            timeout_ms: None,
            device_scale_factor: None,
            hide_scrollbars: false,
            extra_args: Vec::new(),
            allow_private_network: false,
            allow_file_urls: false,
            strict_output_paths: true,
            output_confine_to: None,
        }
    }

    /// Capture raw HTML as a page instead of fetching a URL.
    pub fn html(html: impl Into<String>) -> Self {
        let html = html.into();
        let encoded = urlencode(&html);
        let mut shot = Self::url(format!("data:text/html;charset=utf-8,{encoded}"));
        shot.from_html = true;
        shot.html_raw = Some(html);
        shot
    }

    /// Allow `http(s)://` targets on loopback, RFC1918, link-local, and cloud metadata hosts.
    ///
    /// Default is **deny** — set this only when you trust every URL.
    pub fn allow_private_network(mut self, allow: bool) -> Self {
        self.allow_private_network = allow;
        self
    }

    /// Allow `file://` navigation targets (local disk reads inside Chrome).
    ///
    /// Default is **deny**.
    pub fn allow_file_urls(mut self, allow: bool) -> Self {
        self.allow_file_urls = allow;
        self
    }

    /// Reject output paths that contain `..` (default **true**).
    pub fn strict_output_paths(mut self, strict: bool) -> Self {
        self.strict_output_paths = strict;
        self
    }

    /// Require screenshot/PDF outputs to stay under `base` after canonicalization.
    pub fn confine_output_to(mut self, base: impl Into<PathBuf>) -> Self {
        self.output_confine_to = Some(base.into());
        self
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
        self.validate_guards()?;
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
        self.validate_guards()?;
        let output = self.validate_output_path(output)?;
        let args = self.command_args(kind, &output);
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

    fn validate_guards(&self) -> Result<(), BrowsershotError> {
        validate_chrome_binary_path(&self.chrome_binary)?;
        validate_extra_args(&self.extra_args)?;
        validate_navigation_target(self)
    }

    fn validate_output_path(&self, output: &Path) -> Result<PathBuf, BrowsershotError> {
        if output.as_os_str().is_empty() {
            return Err(BrowsershotError::DisallowedOutputPath("empty output path".into()));
        }
        if self.strict_output_paths
            && output
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return Err(BrowsershotError::DisallowedOutputPath(format!(
                "path contains '..': {}",
                output.display()
            )));
        }
        let resolved = if output.is_absolute() {
            output.to_path_buf()
        } else {
            std::env::current_dir()?.join(output)
        };
        if let Some(base) = &self.output_confine_to {
            let canon_base = base.canonicalize()?;
            let canon_out = canonicalize_output_path(&resolved)?;
            if !canon_out.starts_with(&canon_base) {
                return Err(BrowsershotError::OutputPathEscape {
                    base: canon_base,
                    path: canon_out,
                });
            }
        }
        Ok(resolved)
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
fn validate_chrome_binary_path(binary: &str) -> Result<(), BrowsershotError> {
    if binary.contains(['\0', '\n', '\r']) {
        return Err(BrowsershotError::DisallowedChromeArgument(
            "chrome binary path contains control characters".into(),
        ));
    }
    Ok(())
}

fn validate_extra_args(args: &[String]) -> Result<(), BrowsershotError> {
    for arg in args {
        validate_extra_arg(arg)?;
    }
    Ok(())
}

fn validate_extra_arg(arg: &str) -> Result<(), BrowsershotError> {
    if arg == "--" {
        return Err(BrowsershotError::DisallowedChromeArgument(
            "'--' in extra args ends Chrome flag parsing before capture flags".into(),
        ));
    }
    let lower = arg.to_ascii_lowercase();
    if lower.starts_with("--dump-dom")
        || lower.starts_with("--print-to-pdf")
        || lower.starts_with("--screenshot")
    {
        return Err(BrowsershotError::DisallowedChromeArgument(format!(
            "capture flags cannot be overridden via arg(): {arg}"
        )));
    }
    Ok(())
}

fn validate_navigation_target(shot: &Browsershot) -> Result<(), BrowsershotError> {
    if shot.from_html {
        if let Some(raw) = &shot.html_raw {
            validate_html_no_local_navigation(raw)?;
        }
        if !shot.url.to_ascii_lowercase().starts_with("data:text/html") {
            return Err(BrowsershotError::UnsafeNavigationTarget(
                "HTML capture must use an internal data: URL".into(),
            ));
        }
        return Ok(());
    }
    validate_http_url(
        &shot.url,
        shot.allow_file_urls,
        shot.allow_private_network,
    )
}

fn validate_html_no_local_navigation(html: &str) -> Result<(), BrowsershotError> {
    let lower = html.to_ascii_lowercase();
    if lower.contains("file://") || lower.contains("file:/") {
        return Err(BrowsershotError::UnsafeNavigationTarget(
            "HTML must not reference local file:// URLs".into(),
        ));
    }
    Ok(())
}

fn validate_http_url(
    url: &str,
    allow_file_urls: bool,
    allow_private_network: bool,
) -> Result<(), BrowsershotError> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("file:") {
        if allow_file_urls {
            return Ok(());
        }
        return Err(BrowsershotError::UnsafeNavigationTarget(
            "file:// URLs are disabled (use allow_file_urls(true))".into(),
        ));
    }
    if lower.starts_with("javascript:") || lower.starts_with("vbscript:") {
        return Err(BrowsershotError::UnsafeNavigationTarget(
            "javascript: URLs are not allowed".into(),
        ));
    }
    if lower.starts_with("data:") {
        return Err(BrowsershotError::UnsafeNavigationTarget(
            "use Browsershot::html() for inline HTML instead of data: URLs".into(),
        ));
    }
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err(BrowsershotError::UnsafeNavigationTarget(format!(
            "only http(s):// navigation targets are allowed, got {:?}",
            trimmed
        )));
    }
    if allow_private_network {
        return Ok(());
    }
    let host = extract_host(trimmed)?;
    if host_is_blocked(&host) {
        return Err(BrowsershotError::UnsafeNavigationTarget(format!(
            "host is not allowed without allow_private_network(true): {host}"
        )));
    }
    Ok(())
}

fn extract_host(url: &str) -> Result<String, BrowsershotError> {
    let (_, rest) = url.split_once("://").ok_or_else(|| {
        BrowsershotError::UnsafeNavigationTarget(format!("malformed URL: {url:?}"))
    })?;
    let authority = rest
        .split(&['/', '?', '#'][..])
        .next()
        .unwrap_or(rest);
    let host_part = authority
        .rsplit('@')
        .next()
        .unwrap_or(authority);
    if let Some(end) = host_part.strip_prefix('[').and_then(|h| h.find(']').map(|i| &h[..i])) {
        return Ok(end.to_string());
    }
    Ok(host_part
        .split(':')
        .next()
        .unwrap_or(host_part)
        .to_string())
}

fn host_is_blocked(host: &str) -> bool {
    let host_lower = host.to_ascii_lowercase();
    if matches!(
        host_lower.as_str(),
        "localhost" | "metadata" | "metadata.google.internal"
    ) {
        return true;
    }
    if host_lower.ends_with(".localhost") || host_lower.ends_with(".local") {
        return true;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        if ip.is_loopback() || ip.is_unspecified() {
            return true;
        }
        // `is_private` / `is_link_local` exist only on `Ipv4Addr`, not on the
        // `IpAddr` enum, so match on the variant and use the per-family
        // equivalents (unique-local / unicast link-local for IPv6).
        let non_public = match ip {
            IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
            IpAddr::V6(v6) => v6.is_unique_local() || v6.is_unicast_link_local(),
        };
        return non_public
            || ip == IpAddr::V4(std::net::Ipv4Addr::new(169, 254, 169, 254));
    }
    false
}

fn canonicalize_output_path(path: &Path) -> Result<PathBuf, BrowsershotError> {
    if path.exists() {
        return path.canonicalize().map_err(BrowsershotError::from);
    }
    // Output files usually do not exist yet, and their parent directory may
    // not either. Canonicalizing the (missing) parent directly fails with an
    // I/O error, which masked the confinement check below (an escaping path
    // then surfaced as `Io`, not `OutputPathEscape`) and broke legitimate
    // outputs under a not-yet-created subdirectory. Walk up to the nearest
    // existing ancestor, canonicalize that, and re-append the missing tail.
    let mut missing: Vec<&std::ffi::OsStr> = Vec::new();
    let mut ancestor = path;
    while !ancestor.exists() {
        match ancestor.file_name() {
            Some(name) => missing.push(name),
            None => break,
        }
        match ancestor.parent() {
            Some(p) if !p.as_os_str().is_empty() => ancestor = p,
            _ => break,
        }
    }
    let mut canon = ancestor.canonicalize().map_err(BrowsershotError::from)?;
    for component in missing.iter().rev() {
        canon.push(component);
    }
    Ok(canon)
}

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

    #[test]
    fn file_url_is_rejected_by_default() {
        let err = Browsershot::url("file:///etc/passwd")
            .chrome_binary("definitely-not-a-real-chrome-binary-xyz")
            .screenshot("/tmp/out.png")
            .unwrap_err();
        assert!(matches!(
            err,
            BrowsershotError::UnsafeNavigationTarget(_)
        ));
    }

    #[test]
    fn cloud_metadata_host_is_ssrf_blocked() {
        let err = Browsershot::url("http://169.254.169.254/latest/meta-data/")
            .chrome_binary("definitely-not-a-real-chrome-binary-xyz")
            .screenshot("/tmp/out.png")
            .unwrap_err();
        assert!(matches!(
            err,
            BrowsershotError::UnsafeNavigationTarget(_)
        ));
    }

    #[test]
    fn html_with_file_reference_is_rejected() {
        let err = Browsershot::html("<img src=\"file:///etc/passwd\">")
            .chrome_binary("definitely-not-a-real-chrome-binary-xyz")
            .screenshot("/tmp/out.png")
            .unwrap_err();
        assert!(matches!(
            err,
            BrowsershotError::UnsafeNavigationTarget(_)
        ));
    }

    #[test]
    fn parent_dir_output_path_is_rejected() {
        let err = Browsershot::url("https://example.com")
            .chrome_binary("definitely-not-a-real-chrome-binary-xyz")
            .screenshot("../escape.png")
            .unwrap_err();
        assert!(matches!(
            err,
            BrowsershotError::DisallowedOutputPath(_)
        ));
    }

    #[test]
    fn extra_arg_double_dash_is_rejected() {
        let err = Browsershot::url("https://example.com")
            .arg("--")
            .chrome_binary("definitely-not-a-real-chrome-binary-xyz")
            .screenshot("/tmp/out.png")
            .unwrap_err();
        assert!(matches!(
            err,
            BrowsershotError::DisallowedChromeArgument(_)
        ));
    }

    #[test]
    fn output_confine_blocks_escape() {
        let base = std::env::temp_dir().join(format!(
            "browsershot-confine-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let outside = std::env::temp_dir().join(format!(
            "browsershot-outside-{}",
            std::process::id()
        ));
        let err = Browsershot::url("https://example.com")
            .confine_output_to(&base)
            .chrome_binary("definitely-not-a-real-chrome-binary-xyz")
            .screenshot(outside.join("shot.png"))
            .unwrap_err();
        let _ = std::fs::remove_dir_all(&base);
        assert!(matches!(
            err,
            BrowsershotError::OutputPathEscape { .. }
        ));
    }
}
