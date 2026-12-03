//! Run Google Lighthouse via its CLI and parse the JSON report.
//!
//! [`Lighthouse`] shells out to the `lighthouse` CLI (configurable path),
//! asks it for a JSON report, and parses the category scores into a
//! [`Report`]. Parsing is fully testable without the tool installed —
//! feed a saved JSON report to [`Report::from_json`].
//!
//! ```rust
//! use rupirate_lighthouse::Lighthouse;
//!
//! let lighthouse = Lighthouse::new()
//!     .url("https://example.com")
//!     .lighthouse_binary("lighthouse");
//! // let report = lighthouse.run().unwrap();
//! // println!("performance: {:?}", report.performance);
//! ```

use serde::Deserialize;
use std::path::PathBuf;
use std::process::Command;
use thiserror::Error;

/// Errors that can occur while running Lighthouse.
#[derive(Debug, Error)]
pub enum LighthouseError {
    /// The `lighthouse` binary could not be found or started.
    #[error("lighthouse binary not found or not executable: {0}")]
    BinaryNotFound(String),
    /// Lighthouse ran but exited with a non-zero status.
    #[error("lighthouse exited with status {status}: {stderr}")]
    CommandFailed {
        /// The process exit status.
        status: std::process::ExitStatus,
        /// Anything Lighthouse wrote to stderr.
        stderr: String,
    },
    /// The JSON report could not be parsed.
    #[error("could not parse Lighthouse JSON report: {0}")]
    InvalidReport(#[from] serde_json::Error),
    /// A plain I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// A parsed Lighthouse report: the five category scores (0.0–1.0) plus
/// the audited URL and fetch time.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The URL that was audited.
    pub url: String,
    /// Performance score, 0.0–1.0.
    pub performance: Option<f64>,
    /// Accessibility score, 0.0–1.0.
    pub accessibility: Option<f64>,
    /// Best-practices score, 0.0–1.0.
    pub best_practices: Option<f64>,
    /// SEO score, 0.0–1.0.
    pub seo: Option<f64>,
    /// PWA score, 0.0–1.0.
    pub pwa: Option<f64>,
    /// When the report was generated (ISO 8601), if present.
    pub fetch_time: Option<String>,
}

impl Report {
    /// Parse a Lighthouse JSON report (the `--output=json` document).
    pub fn from_json(json: &str) -> Result<Self, LighthouseError> {
        let raw: RawReport = serde_json::from_str(json)?;
        let score = |name: &str| {
            raw.categories
                .get(name)
                .and_then(|c| c.score)
        };
        Ok(Self {
            url: raw.requested_url.or(raw.final_url).unwrap_or_default(),
            performance: score("performance"),
            accessibility: score("accessibility"),
            best_practices: score("best-practices"),
            seo: score("seo"),
            pwa: score("pwa"),
            fetch_time: raw.fetch_time,
        })
    }

    /// All five category scores as percentages (0–100), where present.
    pub fn scores_percent(&self) -> [(&'static str, Option<f64>); 5] {
        [
            ("performance", self.performance.map(|s| s * 100.0)),
            ("accessibility", self.accessibility.map(|s| s * 100.0)),
            ("best-practices", self.best_practices.map(|s| s * 100.0)),
            ("seo", self.seo.map(|s| s * 100.0)),
            ("pwa", self.pwa.map(|s| s * 100.0)),
        ]
    }

    /// `true` when every present category score is at least `threshold`
    /// (0.0–1.0).
    pub fn passes(&self, threshold: f64) -> bool {
        [
            self.performance,
            self.accessibility,
            self.best_practices,
            self.seo,
            self.pwa,
        ]
        .into_iter()
        .flatten()
        .all(|score| score >= threshold)
    }
}

#[derive(Debug, Deserialize)]
struct RawReport {
    #[serde(rename = "requestedUrl")]
    requested_url: Option<String>,
    #[serde(rename = "finalUrl")]
    final_url: Option<String>,
    #[serde(rename = "fetchTime")]
    fetch_time: Option<String>,
    #[serde(default)]
    categories: std::collections::HashMap<String, RawCategory>,
}

#[derive(Debug, Deserialize)]
struct RawCategory {
    score: Option<f64>,
}

/// Fluent builder for a Lighthouse run.
#[derive(Debug, Clone)]
pub struct Lighthouse {
    url: String,
    binary: PathBuf,
    output_path: Option<PathBuf>,
    extra_args: Vec<String>,
}

impl Lighthouse {
    /// Audit `url`.
    pub fn new() -> Self {
        Self {
            url: String::new(),
            binary: PathBuf::from("lighthouse"),
            output_path: None,
            extra_args: Vec::new(),
        }
    }

    /// The URL to audit.
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }

    /// Override the `lighthouse` binary path.
    pub fn lighthouse_binary(mut self, binary: impl Into<PathBuf>) -> Self {
        self.binary = binary.into();
        self
    }

    /// Also write the JSON report to `path`.
    pub fn output_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.output_path = Some(path.into());
        self
    }

    /// Pass an extra raw argument, e.g. `--preset=desktop`.
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.extra_args.push(arg.into());
        self
    }

    /// The argument list that will be passed to Lighthouse (excluding
    /// the binary). Exposed for inspection and testing.
    pub fn command_args(&self) -> Vec<String> {
        let mut args = vec![
            "--output=json".to_string(),
            "--output-path=stdout".to_string(),
            "--chrome-flags=--headless".to_string(),
            "--quiet".to_string(),
        ];
        args.extend(self.extra_args.iter().cloned());
        // `--` ends flag parsing: a URL starting with `--` is then
        // treated as a positional argument, never as a flag.
        args.push("--".to_string());
        args.push(self.url.clone());
        args
    }

    /// Run Lighthouse and parse the report.
    pub fn run(&self) -> Result<Report, LighthouseError> {
        let output = Command::new(&self.binary)
            .args(self.command_args())
            .output()
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => {
                    LighthouseError::BinaryNotFound(self.binary.display().to_string())
                }
                _ => LighthouseError::Io(e),
            })?;
        if !output.status.success() {
            return Err(LighthouseError::CommandFailed {
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        let json = String::from_utf8_lossy(&output.stdout).into_owned();
        let report = Report::from_json(&json)?;
        if let Some(path) = &self.output_path {
            std::fs::write(path, &json)?;
        }
        Ok(report)
    }
}

impl Default for Lighthouse {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_REPORT: &str = r#"{
        "requestedUrl": "https://example.com/",
        "finalUrl": "https://example.com/",
        "fetchTime": "2026-12-02T10:00:00.000Z",
        "categories": {
            "performance": {"score": 0.92},
            "accessibility": {"score": 1.0},
            "best-practices": {"score": 0.95},
            "seo": {"score": 0.88},
            "pwa": {"score": 0.5}
        }
    }"#;

    #[test]
    fn report_parses_all_category_scores() {
        let report = Report::from_json(SAMPLE_REPORT).unwrap();
        assert_eq!(report.url, "https://example.com/");
        assert_eq!(report.performance, Some(0.92));
        assert_eq!(report.accessibility, Some(1.0));
        assert_eq!(report.best_practices, Some(0.95));
        assert_eq!(report.seo, Some(0.88));
        assert_eq!(report.pwa, Some(0.5));
        assert_eq!(
            report.fetch_time.as_deref(),
            Some("2026-12-02T10:00:00.000Z")
        );
    }

    #[test]
    fn scores_percent_scales_to_100() {
        let report = Report::from_json(SAMPLE_REPORT).unwrap();
        let scores = report.scores_percent();
        assert_eq!(scores[0], ("performance", Some(92.0)));
        assert_eq!(scores[4], ("pwa", Some(50.0)));
    }

    #[test]
    fn passes_uses_a_threshold() {
        let report = Report::from_json(SAMPLE_REPORT).unwrap();
        assert!(!report.passes(0.9)); // pwa is 0.5
        assert!(report.passes(0.5));
    }

    #[test]
    fn invalid_json_is_an_error() {
        assert!(matches!(
            Report::from_json("{not json").unwrap_err(),
            LighthouseError::InvalidReport(_)
        ));
    }

    #[test]
    fn missing_categories_become_none() {
        let report = Report::from_json(r#"{"requestedUrl": "https://example.com/"}"#).unwrap();
        assert_eq!(report.performance, None);
        assert_eq!(report.url, "https://example.com/");
        assert!(report.passes(0.9)); // no scores to fail
    }

    #[test]
    fn command_args_include_json_output_and_url() {
        let args = Lighthouse::new()
            .url("https://example.com")
            .arg("--preset=desktop")
            .command_args();
        assert!(args.contains(&"--output=json".to_string()));
        assert!(args.contains(&"--preset=desktop".to_string()));
        assert_eq!(args.last().unwrap(), "https://example.com");
    }

    #[test]
    fn missing_binary_reports_binary_not_found() {
        let err = Lighthouse::new()
            .url("https://example.com")
            .lighthouse_binary("definitely-not-lighthouse-xyz")
            .run()
            .unwrap_err();
        assert!(matches!(err, LighthouseError::BinaryNotFound(_)));
    }

    #[test]
    fn leading_dash_url_is_separated_from_lighthouse_flags() {
        // L7 (QA): a URL starting with `--` would otherwise be parsed
        // as a Lighthouse flag. A `--` separator must come immediately
        // before the URL.
        let args = Lighthouse::new().url("--evil-flag").command_args();
        let url_pos = args.iter().position(|a| a == "--evil-flag").unwrap();
        assert_eq!(args[url_pos - 1], "--", "args: {args:?}");
        assert_eq!(args.last().unwrap(), "--evil-flag");
    }
}
