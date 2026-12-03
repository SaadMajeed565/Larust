//! Optimize images via CLI tools (jpegoptim, pngquant, gifsicle, svgo).
//!
//! [`OptimizerChain`] runs the right optimizer for each file type, in
//! place. Every tool's binary path is configurable, and tools that are
//! not installed are reported as skipped rather than failing the whole
//! run — the caller decides whether that matters. This mirrors Spatie's
//! Image Optimizer package.
//!
//! ```rust
//! use rupirate_image_optimizer::OptimizerChain;
//!
//! // Optimize a file in place; tools that are not installed are listed
//! // in `report.skipped` instead of failing the run.
//! let result = OptimizerChain::new().optimize("/tmp/photo.jpg");
//! // let report = result.unwrap();
//! // println!("optimized: {}, skipped: {:?}", report.optimized, report.skipped);
//! ```

use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

/// Errors that can occur while optimizing an image.
#[derive(Debug, Error)]
pub enum ImageOptimizerError {
    /// The file does not exist or cannot be read.
    #[error("cannot read image {path}: {source}")]
    Unreadable {
        /// The image path.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The file's extension is not one this crate knows how to optimize.
    #[error("unsupported image type for {0} (expected .jpg, .jpeg, .png, .gif or .svg)")]
    UnsupportedType(PathBuf),
    /// An optimizer binary could not be started (and it was required).
    #[error("optimizer binary not found or not executable: {0}")]
    BinaryNotFound(String),
    /// An optimizer ran but exited with a non-zero status.
    #[error("optimizer {binary} failed with status {status}: {stderr}")]
    OptimizerFailed {
        /// The binary that failed.
        binary: String,
        /// The process exit status.
        status: std::process::ExitStatus,
        /// Anything the tool wrote to stderr.
        stderr: String,
    },
    /// A plain I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// The outcome of optimizing one file.
#[derive(Debug, Clone, Default)]
pub struct OptimizationReport {
    /// The file that was optimized.
    pub path: PathBuf,
    /// `true` if at least one optimizer ran on the file.
    pub optimized: bool,
    /// Optimizer names that were skipped because their binary is missing.
    pub skipped: Vec<String>,
    /// Size in bytes before optimization.
    pub size_before: u64,
    /// Size in bytes after optimization.
    pub size_after: u64,
}

impl OptimizationReport {
    /// Bytes saved (0 if the file grew or nothing ran).
    pub fn bytes_saved(&self) -> u64 {
        self.size_before.saturating_sub(self.size_after)
    }
}

/// One optimizer tool: a binary plus the arguments it needs.
#[derive(Debug, Clone)]
pub struct Optimizer {
    /// The tool's display name, e.g. `"jpegoptim"`.
    pub name: &'static str,
    /// The binary path.
    pub binary: PathBuf,
    /// Arguments passed before the file path.
    pub args: Vec<String>,
}

impl Optimizer {
    fn run(&self, path: &Path) -> Result<Option<String>, ImageOptimizerError> {
        if !binary_exists(&self.binary) {
            return Ok(Some(self.name.to_string()));
        }
        let mut args = self.args.clone();
        args.push(path.display().to_string());
        let output = Command::new(&self.binary).args(&args).output().map_err(|e| {
            match e.kind() {
                std::io::ErrorKind::NotFound => {
                    ImageOptimizerError::BinaryNotFound(self.binary.display().to_string())
                }
                _ => ImageOptimizerError::Io(e),
            }
        })?;
        if !output.status.success() {
            return Err(ImageOptimizerError::OptimizerFailed {
                binary: self.binary.display().to_string(),
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        Ok(None)
    }
}

fn binary_exists(binary: &Path) -> bool {
    if binary.components().count() > 1 {
        // An explicit path: check it directly.
        binary.is_file()
    } else {
        // A bare name: search PATH.
        std::env::var_os("PATH").map_or(false, |paths| {
            std::env::split_paths(&paths).any(|dir| {
                let candidate = dir.join(binary);
                candidate.is_file()
            })
        })
    }
}

/// A chain of image optimizers, one per supported file type.
#[derive(Debug, Clone)]
pub struct OptimizerChain {
    jpegoptim: PathBuf,
    pngquant: PathBuf,
    gifsicle: PathBuf,
    svgo: PathBuf,
}

impl Default for OptimizerChain {
    fn default() -> Self {
        Self::new()
    }
}

impl OptimizerChain {
    /// Create a chain using the default binary names (`jpegoptim`,
    /// `pngquant`, `gifsicle`, `svgo` — resolved via `PATH`).
    pub fn new() -> Self {
        Self {
            jpegoptim: PathBuf::from("jpegoptim"),
            pngquant: PathBuf::from("pngquant"),
            gifsicle: PathBuf::from("gifsicle"),
            svgo: PathBuf::from("svgo"),
        }
    }

    /// Override the `jpegoptim` binary path.
    pub fn jpegoptim(mut self, path: impl Into<PathBuf>) -> Self {
        self.jpegoptim = path.into();
        self
    }

    /// Override the `pngquant` binary path.
    pub fn pngquant(mut self, path: impl Into<PathBuf>) -> Self {
        self.pngquant = path.into();
        self
    }

    /// Override the `gifsicle` binary path.
    pub fn gifsicle(mut self, path: impl Into<PathBuf>) -> Self {
        self.gifsicle = path.into();
        self
    }

    /// Override the `svgo` binary path.
    pub fn svgo(mut self, path: impl Into<PathBuf>) -> Self {
        self.svgo = path.into();
        self
    }

    /// The optimizer(s) that apply to `path`, by extension.
    pub fn optimizers_for(&self, path: &Path) -> Result<Vec<Optimizer>, ImageOptimizerError> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let optimizers = match ext.as_str() {
            "jpg" | "jpeg" => vec![Optimizer {
                name: "jpegoptim",
                binary: self.jpegoptim.clone(),
                args: vec!["--strip-all".to_string(), "--max=85".to_string()],
            }],
            "png" => vec![Optimizer {
                name: "pngquant",
                binary: self.pngquant.clone(),
                args: vec!["--force".to_string(), "--ext=.png".to_string()],
            }],
            "gif" => vec![Optimizer {
                name: "gifsicle",
                binary: self.gifsicle.clone(),
                args: vec!["-b".to_string(), "-O3".to_string()],
            }],
            "svg" => vec![Optimizer {
                name: "svgo",
                binary: self.svgo.clone(),
                args: vec![],
            }],
            _ => {
                return Err(ImageOptimizerError::UnsupportedType(
                    path.to_path_buf(),
                ));
            }
        };
        Ok(optimizers)
    }

    /// Optimize the image at `path` in place. Tools that are not
    /// installed are listed in `report.skipped`; the run still succeeds.
    pub fn optimize(&self, path: impl AsRef<Path>) -> Result<OptimizationReport, ImageOptimizerError> {
        let path = path.as_ref();
        let metadata = std::fs::metadata(path).map_err(|e| {
            ImageOptimizerError::Unreadable {
                path: path.to_path_buf(),
                source: e,
            }
        })?;
        let size_before = metadata.len();
        let optimizers = self.optimizers_for(path)?;
        let mut report = OptimizationReport {
            path: path.to_path_buf(),
            size_before,
            size_after: size_before,
            ..Default::default()
        };
        for optimizer in optimizers {
            match optimizer.run(path)? {
                Some(skipped_name) => report.skipped.push(skipped_name),
                None => report.optimized = true,
            }
        }
        report.size_after = std::fs::metadata(path)
            .map(|m| m.len())
            .unwrap_or(size_before);
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal 1x1 PNG (valid, unoptimized).
    const TINY_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
        0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
        0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
        0xD7, 0x63, 0xF8, 0xFF, 0xFF, 0x3F, 0x00, 0x05, 0xFE, 0x02, 0xFE, 0xDC, 0xCC, 0x59,
        0xE7, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];

    fn write_temp_png(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, TINY_PNG).unwrap();
        path
    }

    #[test]
    fn optimizers_for_picks_the_right_tool_per_extension() {
        let chain = OptimizerChain::new();
        assert_eq!(
            chain.optimizers_for(Path::new("a.jpg")).unwrap()[0].name,
            "jpegoptim"
        );
        assert_eq!(
            chain.optimizers_for(Path::new("a.jpeg")).unwrap()[0].name,
            "jpegoptim"
        );
        assert_eq!(
            chain.optimizers_for(Path::new("a.png")).unwrap()[0].name,
            "pngquant"
        );
        assert_eq!(
            chain.optimizers_for(Path::new("a.gif")).unwrap()[0].name,
            "gifsicle"
        );
        assert_eq!(
            chain.optimizers_for(Path::new("a.svg")).unwrap()[0].name,
            "svgo"
        );
        assert!(matches!(
            chain.optimizers_for(Path::new("a.webp")).unwrap_err(),
            ImageOptimizerError::UnsupportedType(_)
        ));
    }

    #[test]
    fn missing_tools_are_skipped_not_failed() {
        let path = write_temp_png("rupirate-optimizer-test.png");
        let report = OptimizerChain::new()
            .pngquant("definitely-not-pngquant-xyz")
            .optimize(&path)
            .unwrap();
        assert!(!report.optimized);
        assert_eq!(report.skipped, vec!["pngquant".to_string()]);
        assert!(path.exists(), "the file must be left untouched");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn missing_file_is_an_error() {
        let err = OptimizerChain::new()
            .optimize("/tmp/definitely-not-a-real-image-xyz.png")
            .unwrap_err();
        assert!(matches!(err, ImageOptimizerError::Unreadable { .. }));
    }

    #[test]
    fn custom_binary_paths_are_used() {
        let chain = OptimizerChain::new().jpegoptim("/opt/tools/jpegoptim");
        let optimizer = chain.optimizers_for(Path::new("a.jpg")).unwrap();
        assert_eq!(optimizer[0].binary, PathBuf::from("/opt/tools/jpegoptim"));
    }

    #[test]
    fn a_real_optimizer_actually_runs_when_present() {
        // pngquant is not installed on this machine, so use a stand-in:
        // a binary that exists and exits 0. `true` is perfect for that.
        let path = write_temp_png("rupirate-optimizer-test2.png");
        let report = OptimizerChain::new()
            .pngquant("true")
            .optimize(&path)
            .unwrap();
        assert!(report.optimized);
        assert!(report.skipped.is_empty());
        let _ = std::fs::remove_file(&path);
    }
}
