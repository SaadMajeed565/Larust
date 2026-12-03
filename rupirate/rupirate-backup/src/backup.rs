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
    exclude_tables: Vec<String>,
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
            exclude_tables: parse_exclude_tables(&config.exclude_tables),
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
        match self.write_archive(&path) {
            Ok(result) => Ok(result),
            Err(error) => {
                // Never leave a half-written archive that looks like a
                // successful backup on the next `list()` / restore.
                let _ = std::fs::remove_file(&path);
                Err(error)
            }
        }
    }

    fn write_archive(&self, path: &Path) -> laravel::Result<BackupResult> {
        let file = File::create(path)?;
        // SECURITY (Phase 3): the archive contains the database — never
        // leave it group/world-readable under a permissive umask.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        let mut count = 0usize;

        for source in &self.sources {
            // Symlinks are skipped so a planted link cannot pull
            // `/etc/shadow` (or the live DB) into the archive.
            if source.is_symlink() {
                continue;
            }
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
                if db_path.is_file() && !db_path.is_symlink() {
                    if self.exclude_tables.is_empty() {
                        add_file(&mut zip, &db_path, "database.sqlite", options)?;
                    } else {
                        // M12: archive a sanitized copy, never the live
                        // file — its sessions table holds usable login IDs.
                        let sanitized =
                            sanitized_database_copy(&db_path, &self.exclude_tables)?;
                        let added =
                            add_file(&mut zip, &sanitized, "database.sqlite", options);
                        let _ = std::fs::remove_file(&sanitized);
                        added?;
                    }
                    count += 1;
                }
            }
        }

        zip.finish()?;
        let size = std::fs::metadata(path)?.len();
        Ok(BackupResult {
            path: path.to_path_buf(),
            size_bytes: size,
            files: count,
        })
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
        let cutoff =
            SystemTime::now() - std::time::Duration::from_secs(self.keep_days as u64 * 86_400);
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

/// Split the comma-separated `BACKUP_EXCLUDE_TABLES` value into table names.
fn parse_exclude_tables(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// Copy a SQLite database, delete every row of the excluded tables from
/// the copy, and `VACUUM` it so the deleted rows' bytes don't linger in
/// free pages. The live database is never touched.
///
/// Uses the `sqlite3` CLI — the same tool the db-dumper package already
/// shells out to. Fails closed: a missing CLI, an invalid table name, or
/// a failed statement aborts the backup instead of archiving live
/// sessions. Tables that don't exist are skipped, so the exclusion never
/// breaks a backup of an app without that table.
fn sanitized_database_copy(db_path: &Path, tables: &[String]) -> laravel::Result<PathBuf> {
    for table in tables {
        let mut chars = table.chars();
        let valid = !table.is_empty()
            && chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !valid {
            return Err(laravel::Error::msg(format!(
                "invalid table name in backup exclusion list: {table}"
            )));
        }
    }
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = std::env::temp_dir().join(format!(
        "rupirate-backup-sanitized-{}-{nanos}.sqlite",
        std::process::id()
    ));
    std::fs::copy(db_path, &temp)?;
    for table in tables {
        if !sqlite_table_exists(&temp, table)? {
            continue;
        }
        run_sqlite3(&temp, &format!("DELETE FROM \"{table}\";"))?;
    }
    run_sqlite3(&temp, "VACUUM;")?;
    Ok(temp)
}

fn sqlite_table_exists(db_path: &Path, table: &str) -> laravel::Result<bool> {
    let out = run_sqlite3(
        db_path,
        &format!(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '{table}';"
        ),
    )?;
    Ok(out.trim() == "1")
}

fn run_sqlite3(db_path: &Path, sql: &str) -> laravel::Result<String> {
    let output = std::process::Command::new("sqlite3")
        .arg(db_path)
        .arg(sql)
        .output()
        .map_err(|error| {
            laravel::Error::msg(format!(
                "sqlite3 CLI is required to exclude tables from backups: {error}"
            ))
        })?;
    if !output.status.success() {
        return Err(laravel::Error::msg(format!(
            "sqlite3 {sql} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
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
        // Do not follow symlinks — they can point outside the source tree.
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let relative = path.strip_prefix(root).unwrap_or(&path);
        let name = relative.to_string_lossy().replace('\\', "/");
        if file_type.is_dir() {
            zip.add_directory(format!("{name}/"), options)?;
            count += add_dir(zip, root, &path, skip, options)?;
        } else if file_type.is_file() {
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
        names.push(archive.by_index(i)?.name()?.to_string());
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
    use std::process::Command;

    /// Run the `sqlite3` CLI against a database file, returning stdout.
    fn sqlite3(db: &Path, sql: &str) -> String {
        let output = Command::new("sqlite3")
            .arg(db)
            .arg(sql)
            .output()
            .expect("sqlite3 CLI must be installed for backup tests");
        assert!(
            output.status.success(),
            "sqlite3 {sql} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    fn make_db(dir: &Path) -> PathBuf {
        let db = dir.join("app.sqlite");
        sqlite3(
            &db,
            "CREATE TABLE sessions (id TEXT PRIMARY KEY, payload TEXT); \
             CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT); \
             INSERT INTO sessions VALUES ('sess-live-1', 'secret-payload-1'), ('sess-live-2', 'secret-payload-2'); \
             INSERT INTO users VALUES (1, 'Ada');",
        );
        db
    }

    fn backup_config(dir: &Path, db: &Path, exclude_tables: &str) -> BackupConfig {
        BackupConfig {
            sources: dir.join("src").to_string_lossy().into_owned(),
            destination: dir.join("out").to_string_lossy().into_owned(),
            keep_days: 30,
            include_database: true,
            database_url: format!("sqlite://{}?mode=rwc", db.display()),
            exclude_tables: exclude_tables.to_string(),
        }
    }

    fn extract_db_bytes(result: &BackupResult) -> Vec<u8> {
        zip_entry_bytes(&result.path, "database.sqlite").unwrap()
    }

    #[test]
    fn backup_filename_format() {
        let at = DateTime::parse_from_rfc3339("2026-12-02T11:05:38+00:00")
            .unwrap()
            .with_timezone(&Utc);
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

    /// M12 (QA-REPORT): backups must not contain live session IDs. The
    /// sessions table is excluded from the archived database copy, while
    /// every other table is kept intact.
    #[test]
    fn backup_excludes_sessions_table_from_database_copy() {
        let dir = std::env::temp_dir().join("rupirate-backup-test-exclude-sessions");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.txt"), b"hello").unwrap();
        let db = make_db(&dir);

        let result = Backup::new(&backup_config(&dir, &db, "sessions"))
            .run()
            .unwrap();
        let archived = dir.join("archived.sqlite");
        std::fs::write(&archived, extract_db_bytes(&result)).unwrap();

        assert_eq!(
            sqlite3(&archived, "SELECT COUNT(*) FROM sessions;"),
            "0",
            "archived database must hold no live sessions"
        );
        assert_eq!(
            sqlite3(&archived, "SELECT COUNT(*) FROM users;"),
            "1",
            "other tables must survive the exclusion"
        );
        assert_eq!(
            sqlite3(&archived, "SELECT name FROM users WHERE id = 1;"),
            "Ada"
        );
        // The live database is untouched by the backup.
        assert_eq!(sqlite3(&db, "SELECT COUNT(*) FROM sessions;"), "2");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Excluding a table that does not exist must not fail the backup.
    #[test]
    fn backup_exclude_missing_table_is_a_noop() {
        let dir = std::env::temp_dir().join("rupirate-backup-test-exclude-missing");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.txt"), b"hello").unwrap();
        let db = make_db(&dir);

        let result = Backup::new(&backup_config(&dir, &db, "no_such_table"))
            .run()
            .unwrap();
        let archived = dir.join("archived.sqlite");
        std::fs::write(&archived, extract_db_bytes(&result)).unwrap();
        assert_eq!(sqlite3(&archived, "SELECT COUNT(*) FROM sessions;"), "2");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An empty exclusion list keeps the old behaviour (whole DB archived).
    #[test]
    fn backup_exclude_empty_keeps_whole_database() {
        let dir = std::env::temp_dir().join("rupirate-backup-test-exclude-empty");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.txt"), b"hello").unwrap();
        let db = make_db(&dir);

        let result = Backup::new(&backup_config(&dir, &db, "")).run().unwrap();
        let archived = dir.join("archived.sqlite");
        std::fs::write(&archived, extract_db_bytes(&result)).unwrap();
        assert_eq!(sqlite3(&archived, "SELECT COUNT(*) FROM sessions;"), "2");
        let _ = std::fs::remove_dir_all(&dir);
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
            exclude_tables: String::new(),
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

    #[test]
    fn backup_archive_is_owner_only() {
        // SECURITY (Phase 3): a backup archive contains the database
        // (password hashes and all) — it must not be world-readable
        // under a permissive umask.
        let dir = std::env::temp_dir().join("rupirate-backup-test-perms");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"hello").unwrap();
        let config = BackupConfig {
            sources: dir.to_string_lossy().into_owned(),
            destination: dir.join("out").to_string_lossy().into_owned(),
            keep_days: 30,
            include_database: false,
            database_url: String::new(),
            exclude_tables: String::new(),
        };
        let result = Backup::new(&config).run().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&result.path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "backup archive must be owner-only, got {mode:o}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_skips_symlinks_inside_sources() {
        let dir = std::env::temp_dir().join("rupirate-backup-test-symlink");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.txt"), b"hello").unwrap();
        let outside = dir.join("secret.txt");
        std::fs::write(&outside, b"do-not-backup").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, dir.join("src/link.txt")).unwrap();
        }
        #[cfg(not(unix))]
        {
            let _ = outside;
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let config = BackupConfig {
            sources: dir.join("src").to_string_lossy().into_owned(),
            destination: dir.join("out").to_string_lossy().into_owned(),
            keep_days: 30,
            include_database: false,
            database_url: String::new(),
            exclude_tables: String::new(),
        };
        let result = Backup::new(&config).run().unwrap();
        let names = zip_entry_names(&result.path).unwrap();
        assert!(names.contains(&"a.txt".to_string()));
        assert!(
            !names.iter().any(|n| n.contains("link") || n.contains("secret")),
            "symlink target must not appear in archive: {names:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
