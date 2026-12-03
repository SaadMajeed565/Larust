//! The backup service: zip the app's files (and its SQLite database)
//! into a timestamped archive, and prune old archives.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{DateTime, Utc};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::config::BackupConfig;

/// One finished backup archive.
#[derive(Debug, Clone)]
pub struct BackupResult {
    pub path: PathBuf,
    pub size_bytes: u64,
    pub files: usize,
}

/// One existing backup archive on disk.
#[derive(Debug, Clone)]
pub struct BackupFile {
    pub path: PathBuf,
    pub created_at: SystemTime,
    pub size_bytes: u64,
}

/// Create timestamped zip backups of the application.
pub struct Backup {
    sources: Vec<PathBuf>,
    destination: PathBuf,
    keep_days: u32,
    include_database: bool,
    database_url: String,
}

impl Backup {
    pub fn new(config: &BackupConfig) -> Self {
        Self {
            sources: config
                .sources
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .collect(),
            destination: PathBuf::from(&config.destination),
            keep_days: config.keep_days,
            include_database: config.include_database,
            database_url: config.database_url.clone(),
        }
    }

    pub fn sources(&self) -> &[PathBuf] {
        &self.sources
    }

    pub fn destination(&self) -> &Path {
        &self.destination
    }

    pub fn keep_days(&self) -> u32 {
        self.keep_days
    }

    /// Archive name for a point in time, e.g. `backup-20261202-110538.zip`.
    pub fn backup_filename(at: DateTime<Utc>) -> String {
        format!("backup-{}.zip", at.format("%Y%m%d-%H%M%S"))
    }

    /// Run a backup now. Returns the archive's path, size, and file count.
    pub fn run(&self) -> laravel::Result<BackupResult> {
        std::fs::create_dir_all(&self.destination)?;
        let path = self.destination.join(Self::backup_filename(Utc::now()));
        let file = File::create(&path)?;
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut count = 0usize;

        for source in &self.sources {
            if source.is_file() {
                let name = source.file_name().map(|n| n.to_string_lossy().into_owned());
                if let Some(name) = name {
                    add_file(&mut zip, source, &name, options)?;
                    count += 1;
                }
            } else if source.is_dir() {
                count += add_dir(&mut zip, source, source, &self.destination, options)?;
            }
        }

        if self.include_database {
            if let Some(db_path) = sqlite_path(&self.database_url) {
                if db_path.is_file() {
                    add_file(&mut zip, &db_path, "database.sqlite", options)?;
                    count += 1;
                }
            }
        }

        zip.finish()?;
        let size = std::fs::metadata(&path)?.len();
        Ok(BackupResult { path, size_bytes: size, files: count })
    }

    /// Existing backups, newest first.
    pub fn list(&self) -> Vec<BackupFile> {
        let mut out = Vec::new();
        let Ok(entries) = std::fs::read_dir(&self.destination) else {
            return out;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("zip") {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                out.push(BackupFile {
                    path,
                    created_at: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    size_bytes: meta.len(),
                });
            }
        }
        out.sort_by_key(|b| std::cmp::Reverse(b.created_at));
        out
    }

    /// Delete backups older than the configured retention. Returns how
    /// many were removed.
    pub fn clean(&self) -> laravel::Result<usize> {
        let cutoff = SystemTime::now() - std::time::Duration::from_secs(self.keep_days as u64 * 86_400);
        let mut removed = 0usize;
        for backup in self.list() {
            if backup.created_at < cutoff {
                std::fs::remove_file(&backup.path)?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

/// Path of the SQLite database file for a `sqlite:` URL, if any.
pub fn sqlite_path(database_url: &str) -> Option<PathBuf> {
    let rest = database_url
        .strip_prefix("sqlite://")
        .or_else(|| database_url.strip_prefix("sqlite:"))?;
    let path = rest.split('?').next()?;
    if path.is_empty() || path == ":memory:" {
        return None;
    }
    Some(PathBuf::from(path))
}

fn add_file<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    path: &Path,
    name_in_zip: &str,
    options: SimpleFileOptions,
) -> laravel::Result<()> {
    let mut file = File::open(path)?;
    zip.start_file(name_in_zip, options)?;
    std::io::copy(&mut file, zip)?;
    Ok(())
}

fn add_dir<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    root: &Path,
    dir: &Path,
    skip: &Path,
    options: SimpleFileOptions,
) -> laravel::Result<usize> {
    let mut count = 0usize;
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        // Never back up the destination directory: it holds the archive
        // being written.
        if path == skip {
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let name = relative.to_string_lossy().replace('\\', "/");
        if path.is_dir() {
            zip.add_directory(format!("{name}/"), options)?;
            count += add_dir(zip, root, &path, skip, options)?;
        } else if path.is_file() {
            let mut file = File::open(&path)?;
            zip.start_file(name, options)?;
            std::io::copy(&mut file, zip)?;
            count += 1;
        }
    }
    Ok(count)
}

/// Read a zip archive's entry names (for tests and verification).
pub fn zip_entry_names(path: &Path) -> laravel::Result<Vec<String>> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut names = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        names.push(archive.by_index(i)?.name().to_string());
    }
    Ok(names)
}

/// Read one entry's bytes from a zip archive.
pub fn zip_entry_bytes(path: &Path, name: &str) -> laravel::Result<Vec<u8>> {
    let file = File::open(path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut entry = archive.by_name(name)?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_filename_format() {
        let at = DateTime::parse_from_rfc3339("2026-12-02T11:05:38+00:00").unwrap().with_timezone(&Utc);
        assert_eq!(Backup::backup_filename(at), "backup-20261202-110538.zip");
    }

    #[test]
    fn sqlite_path_parsing() {
        assert_eq!(
            sqlite_path("sqlite://database/database.sqlite?mode=rwc"),
            Some(PathBuf::from("database/database.sqlite"))
        );
        assert_eq!(sqlite_path("sqlite::memory:"), None);
        assert_eq!(sqlite_path("postgres://localhost/app"), None);
        assert_eq!(sqlite_path(""), None);
    }

    #[test]
    fn zip_round_trip() {
        let dir = std::env::temp_dir().join("rupirate-backup-test-zip");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        std::fs::write(dir.join("sub/b.txt"), b"world").unwrap();

        let config = BackupConfig {
            sources: dir.to_string_lossy().into_owned(),
            destination: dir.join("out").to_string_lossy().into_owned(),
            keep_days: 30,
            include_database: false,
            database_url: String::new(),
        };
        let backup = Backup::new(&config);
        let result = backup.run().unwrap();
        assert_eq!(result.files, 2);
        assert!(result.path.exists());

        let names = zip_entry_names(&result.path).unwrap();
        assert!(names.contains(&"a.txt".to_string()));
        assert!(names.contains(&"sub/b.txt".to_string()));
        assert_eq!(zip_entry_bytes(&result.path, "a.txt").unwrap(), b"hello");
        assert_eq!(backup.list().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
