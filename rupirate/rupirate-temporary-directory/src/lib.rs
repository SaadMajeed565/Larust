//! Managed temporary directories with automatic cleanup.
//!
//! [`TemporaryDirectory`] creates a uniquely named directory inside the
//! system temp dir (or a chosen parent) and deletes it — recursively —
//! when it is dropped, unless [`TemporaryDirectory::keep`] was called.
//! This mirrors Spatie's Temporary Directory package.
//!
//! ```rust
//! use rupirate_temporary_directory::TemporaryDirectory;
//!
//! let dir = TemporaryDirectory::new().unwrap();
//! let file = dir.path().join("notes.txt");
//! std::fs::write(&file, "hello").unwrap();
//! assert!(file.exists());
//! // `dir` is deleted automatically when it goes out of scope.
//! ```

use std::path::{Path, PathBuf};
use thiserror::Error;

/// Errors that can occur while managing a temporary directory.
#[derive(Debug, Error)]
pub enum TemporaryDirectoryError {
    /// The directory could not be created.
    #[error("could not create temporary directory: {0}")]
    Create(#[source] std::io::Error),
    /// The directory could not be deleted.
    #[error("could not delete temporary directory {path}: {source}")]
    Delete {
        /// The directory that could not be deleted.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// A caller-supplied name fragment would escape the parent directory.
    #[error("temporary directory prefix must be a single path segment without separators: {0:?}")]
    InvalidPrefix(String),
}

/// A temporary directory that cleans itself up on drop.
#[derive(Debug)]
pub struct TemporaryDirectory {
    path: PathBuf,
    keep: bool,
}

impl TemporaryDirectory {
    /// Create a new uniquely named directory inside the system temp dir.
    pub fn new() -> Result<Self, TemporaryDirectoryError> {
        Self::in_dir(std::env::temp_dir())
    }

    /// Create a new uniquely named directory inside `parent`.
    pub fn in_dir(parent: impl AsRef<Path>) -> Result<Self, TemporaryDirectoryError> {
        let parent = parent.as_ref();
        let mut counter = 0u32;
        loop {
            let name = format!("rupirate-{}-{}", std::process::id(), unique_suffix());
            let path = parent.join(name);
            match std::fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self { path, keep: false });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    counter += 1;
                    if counter > 100 {
                        return Err(TemporaryDirectoryError::Create(e));
                    }
                    continue;
                }
                Err(e) => return Err(TemporaryDirectoryError::Create(e)),
            }
        }
    }

    /// Create a new uniquely named directory inside the system temp dir,
    /// with `prefix` in its name (useful when grepping a temp listing).
    ///
    /// `prefix` must be a single path segment (no `/`, `\`, `..`, or NULs)
    /// so a hostile value cannot escape the temp parent.
    pub fn with_prefix(prefix: &str) -> Result<Self, TemporaryDirectoryError> {
        validate_name_fragment(prefix)?;
        let parent = std::env::temp_dir();
        let mut counter = 0u32;
        loop {
            let name = format!("{prefix}-{}-{}", std::process::id(), unique_suffix());
            let path = parent.join(name);
            match std::fs::create_dir(&path) {
                Ok(()) => {
                    return Ok(Self { path, keep: false });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    counter += 1;
                    if counter > 100 {
                        return Err(TemporaryDirectoryError::Create(e));
                    }
                    continue;
                }
                Err(e) => return Err(TemporaryDirectoryError::Create(e)),
            }
        }
    }

    /// The directory's path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Delete the directory now (recursively) and prevent the drop
    /// handler from trying again. Returns an error if deletion fails;
    /// the directory is still attempted again on drop.
    pub fn delete(mut self) -> Result<(), TemporaryDirectoryError> {
        self.delete_inner()
    }

    /// Keep the directory when this value is dropped instead of deleting
    /// it. Useful for debugging; the caller takes ownership of the path.
    pub fn keep(mut self) -> PathBuf {
        self.keep = true;
        self.path.clone()
    }

    fn delete_inner(&mut self) -> Result<(), TemporaryDirectoryError> {
        match std::fs::remove_dir_all(&self.path) {
            Ok(()) => {
                self.keep = true; // deleted already; drop must not retry
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.keep = true;
                Ok(())
            }
            Err(e) => Err(TemporaryDirectoryError::Delete {
                path: self.path.clone(),
                source: e,
            }),
        }
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        if !self.keep {
            // Best effort: nothing sensible to do with the error in Drop,
            // and panicking in Drop would be worse.
            let _ = self.delete_inner();
        }
    }
}

/// A short random suffix so two directories created in the same process
/// never collide. Uses the time and a counter; no external RNG needed.
fn unique_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{nanos:x}-{n:x}")
}

/// Reject name fragments that would let `Path::join` climb out of the
/// chosen parent (e.g. `../etc` or `foo/bar`). Backslashes are rejected
/// on every OS so a Windows-style path cannot sneak through on Unix.
fn validate_name_fragment(fragment: &str) -> Result<(), TemporaryDirectoryError> {
    use std::path::{Component, Path};
    if fragment.is_empty() || fragment.contains('\0') || fragment.contains('\\') {
        return Err(TemporaryDirectoryError::InvalidPrefix(fragment.to_string()));
    }
    let mut components = Path::new(fragment).components();
    match (components.next(), components.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(TemporaryDirectoryError::InvalidPrefix(fragment.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_is_created_and_auto_deleted() {
        let path;
        {
            let dir = TemporaryDirectory::new().unwrap();
            path = dir.path().to_path_buf();
            assert!(path.is_dir());
            std::fs::write(path.join("file.txt"), "hello").unwrap();
            assert!(path.join("file.txt").exists());
        }
        assert!(!path.exists(), "directory should be gone after drop");
    }

    #[test]
    fn explicit_delete_removes_the_directory() {
        let dir = TemporaryDirectory::new().unwrap();
        let path = dir.path().to_path_buf();
        dir.delete().unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn keep_prevents_deletion() {
        let dir = TemporaryDirectory::new().unwrap();
        let path = dir.keep();
        assert!(path.is_dir());
        std::fs::remove_dir_all(&path).unwrap();
    }

    #[test]
    fn with_prefix_uses_the_prefix() {
        let dir = TemporaryDirectory::with_prefix("my-test").unwrap();
        let name = dir.path().file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("my-test-"));
    }

    #[test]
    fn two_directories_do_not_collide() {
        let a = TemporaryDirectory::new().unwrap();
        let b = TemporaryDirectory::new().unwrap();
        assert_ne!(a.path(), b.path());
    }

    #[test]
    fn in_dir_places_it_under_the_parent() {
        let parent = TemporaryDirectory::new().unwrap();
        let child = TemporaryDirectory::in_dir(parent.path()).unwrap();
        assert!(child.path().starts_with(parent.path()));
    }

    #[test]
    fn with_prefix_rejects_path_separators() {
        for prefix in ["../escape", "foo/bar", "foo\\bar", "..", ""] {
            let err = TemporaryDirectory::with_prefix(prefix).unwrap_err();
            assert!(
                matches!(err, TemporaryDirectoryError::InvalidPrefix(_)),
                "prefix {prefix:?} should be rejected, got {err:?}"
            );
        }
    }
}
