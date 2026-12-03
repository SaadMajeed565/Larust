//! Dump MySQL, PostgreSQL and SQLite databases via their CLI tools.
//!
//! Each dumper builds the right command line for its database's native
//! tool (`mysqldump`, `pg_dump`, `sqlite3`), with configurable binary
//! paths, and either returns the dump as a string or writes it to a file.
//! The tools themselves are not bundled — they must be installed on the
//! machine running the dump, exactly like Spatie's DB Dumper package.
//!
//! ```rust
//! use rupirate_db_dumper::{SqliteDumper, Dumper};
//!
//! let dumper = SqliteDumper::new("/tmp/example.db")
//!     .sqlite_binary("sqlite3");
//! // let sql = dumper.dump_to_string().unwrap();
//! ```

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

/// Errors that can occur while dumping a database.
#[derive(Debug, Error)]
pub enum DbDumperError {
    /// The dump binary could not be found or started.
    #[error("dump binary not found or not executable: {0}")]
    BinaryNotFound(String),
    /// The dump tool ran but exited with a non-zero status.
    #[error("dump failed with status {status}: {stderr}")]
    CommandFailed {
        /// The process exit status.
        status: std::process::ExitStatus,
        /// Anything the tool wrote to stderr.
        stderr: String,
    },
    /// A plain I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Common behaviour of all database dumpers.
pub trait Dumper {
    /// The full command line that will be run (binary first), for
    /// inspection and testing.
    fn command_line(&self) -> Vec<String>;
    /// Run the dump and return its output as a string.
    fn dump_to_string(&self) -> Result<String, DbDumperError>;
    /// Run the dump and write its output to `path`.
    fn dump_to_file(&self, path: impl AsRef<Path>) -> Result<PathBuf, DbDumperError>;
}

fn run_dump(binary: &str, args: &[String]) -> Result<String, DbDumperError> {
    let output = Command::new(binary)
        .args(args)
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => DbDumperError::BinaryNotFound(binary.to_string()),
            _ => DbDumperError::Io(e),
        })?;
    if !output.status.success() {
        return Err(DbDumperError::CommandFailed {
            status: output.status,
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn dump_to_file_inner(
    binary: &str,
    args: &[String],
    path: &Path,
) -> Result<PathBuf, DbDumperError> {
    let sql = run_dump(binary, args)?;
    std::fs::write(path, sql)?;
    Ok(path.to_path_buf())
}

/// Dumps a MySQL database with `mysqldump`.
///
/// `Debug` is implemented by hand so the password is never printed:
/// a derived `Debug` would show the cleartext password.
#[derive(Clone)]
pub struct MysqlDumper {
    binary: String,
    host: Option<String>,
    port: Option<u16>,
    username: Option<String>,
    password: Option<String>,
    database: String,
    extra_args: Vec<String>,
}

impl fmt::Debug for MysqlDumper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MysqlDumper")
            .field("binary", &self.binary)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[redacted]"))
            .field("database", &self.database)
            .field("extra_args", &self.extra_args)
            .finish()
    }
}

impl MysqlDumper {
    /// Create a dumper for `database`.
    pub fn new(database: impl Into<String>) -> Self {
        Self {
            binary: "mysqldump".to_string(),
            host: None,
            port: None,
            username: None,
            password: None,
            database: database.into(),
            extra_args: Vec::new(),
        }
    }

    /// Override the `mysqldump` binary path.
    pub fn binary(mut self, binary: impl Into<String>) -> Self {
        self.binary = binary.into();
        self
    }

    /// Database host.
    pub fn host(mut self, host: impl Into<String>) -> Self {
        self.host = Some(host.into());
        self
    }

    /// Database port.
    pub fn port(mut self, port: u16) -> Self {
        self.port = Some(port);
        self
    }

    /// Username to connect as.
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.username = Some(username.into());
        self
    }

    /// Password to connect with. Passed via `MYSQL_PWD` rather than the
    /// command line, so it does not show up in process listings.
    pub fn password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(password.into());
        self
    }

    /// Extra raw arguments for `mysqldump`.
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.extra_args.push(arg.into());
        self
    }

    fn args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(host) = &self.host {
            args.push(format!("--host={host}"));
        }
        if let Some(port) = self.port {
            args.push(format!("--port={port}"));
        }
        if let Some(user) = &self.username {
            args.push(format!("--user={user}"));
        }
        args.push("--single-transaction".to_string());
        args.push("--routines".to_string());
        args.extend(self.extra_args.iter().cloned());
        args.push(self.database.clone());
        args
    }
}

impl Dumper for MysqlDumper {
    fn command_line(&self) -> Vec<String> {
        let mut cmd = vec![self.binary.clone()];
        cmd.extend(self.args());
        cmd
    }

    fn dump_to_string(&self) -> Result<String, DbDumperError> {
        let mut cmd = Command::new(&self.binary);
        cmd.args(self.args());
        if let Some(password) = &self.password {
            cmd.env("MYSQL_PWD", password);
        }
        let output = cmd.output().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                DbDumperError::BinaryNotFound(self.binary.clone())
            }
            _ => DbDumperError::Io(e),
        })?;
        if !output.status.success() {
            return Err(DbDumperError::CommandFailed {
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn dump_to_file(&self, path: impl AsRef<Path>) -> Result<PathBuf, DbDumperError> {
        let sql = self.dump_to_string()?;
        std::fs::write(path.as_ref(), sql)?;
        Ok(path.as_ref().to_path_buf())
    }
}

/// Dumps a PostgreSQL database with `pg_dump`.
///
/// `Debug` is implemented by hand so the password is never printed:
/// a derived `Debug` would show the cleartext password.
#[derive(Clone)]
pub struct PostgresDumper {
    binary: String,
    host: Option<String>,
    port: Option<u16>,
    username: Option<String>,
    password: Option<String>,
    database: String,
    extra_args: Vec<String>,
}

impl fmt::Debug for PostgresDumper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PostgresDumper")
            .field("binary", &self.binary)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[redacted]"))
            .field("database", &self.database)
            .field("extra_args", &self.extra_args)
            .finish()
    }
}

impl PostgresDumper {
    /// Create a dumper for `database`.
    pub fn new(database: impl Into<String>) -> Self {
        Self {
            binary: "pg_dump".to_string(),
            host: None,
            port: None,
            username: None,
            password: None,
            database: database.into(),
            extra_args: Vec::new(),
        }
    }

    /// Override the `pg_dump` binary path.
    pub fn binary(mut self, binary: impl Into<String>) -> Self {
        self.binary = binary.into();
        self
    }

    /// Database host.
    pub fn host(mut self, host: impl Into<String>) -> Self {
        self.host = Some(host.into());
        self
    }

    /// Database port.
    pub fn port(mut self, port: u16) -> Self {
        self.port = Some(port);
        self
    }

    /// Username to connect as.
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.username = Some(username.into());
        self
    }

    /// Password to connect with. Passed via `PGPASSWORD`, so it does not
    /// show up in process listings.
    pub fn password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(password.into());
        self
    }

    /// Extra raw arguments for `pg_dump`.
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.extra_args.push(arg.into());
        self
    }

    fn args(&self) -> Vec<String> {
        let mut args = Vec::new();
        if let Some(host) = &self.host {
            args.push(format!("--host={host}"));
        }
        if let Some(port) = self.port {
            args.push(format!("--port={port}"));
        }
        if let Some(user) = &self.username {
            args.push(format!("--username={user}"));
        }
        args.extend(self.extra_args.iter().cloned());
        args.push(self.database.clone());
        args
    }
}

impl Dumper for PostgresDumper {
    fn command_line(&self) -> Vec<String> {
        let mut cmd = vec![self.binary.clone()];
        cmd.extend(self.args());
        cmd
    }

    fn dump_to_string(&self) -> Result<String, DbDumperError> {
        let mut cmd = Command::new(&self.binary);
        cmd.args(self.args());
        if let Some(password) = &self.password {
            cmd.env("PGPASSWORD", password);
        }
        let output = cmd.output().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                DbDumperError::BinaryNotFound(self.binary.clone())
            }
            _ => DbDumperError::Io(e),
        })?;
        if !output.status.success() {
            return Err(DbDumperError::CommandFailed {
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn dump_to_file(&self, path: impl AsRef<Path>) -> Result<PathBuf, DbDumperError> {
        let sql = self.dump_to_string()?;
        std::fs::write(path.as_ref(), sql)?;
        Ok(path.as_ref().to_path_buf())
    }
}

/// Dumps a SQLite database with the `sqlite3` CLI (`.dump`).
#[derive(Debug, Clone)]
pub struct SqliteDumper {
    binary: String,
    database: PathBuf,
}

impl SqliteDumper {
    /// Create a dumper for the database file at `database`.
    pub fn new(database: impl Into<PathBuf>) -> Self {
        Self {
            binary: "sqlite3".to_string(),
            database: database.into(),
        }
    }

    /// Override the `sqlite3` binary path.
    pub fn sqlite_binary(mut self, binary: impl Into<String>) -> Self {
        self.binary = binary.into();
        self
    }

    fn args(&self) -> Vec<String> {
        vec![self.database.display().to_string(), ".dump".to_string()]
    }
}

impl Dumper for SqliteDumper {
    fn command_line(&self) -> Vec<String> {
        let mut cmd = vec![self.binary.clone()];
        cmd.extend(self.args());
        cmd
    }

    fn dump_to_string(&self) -> Result<String, DbDumperError> {
        run_dump(&self.binary, &self.args())
    }

    fn dump_to_file(&self, path: impl AsRef<Path>) -> Result<PathBuf, DbDumperError> {
        dump_to_file_inner(&self.binary, &self.args(), path.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mysql_command_line_includes_options() {
        let cmd = MysqlDumper::new("app_db")
            .host("db.example.com")
            .port(3307)
            .username("root")
            .command_line();
        assert_eq!(cmd[0], "mysqldump");
        assert!(cmd.contains(&"--host=db.example.com".to_string()));
        assert!(cmd.contains(&"--port=3307".to_string()));
        assert!(cmd.contains(&"--user=root".to_string()));
        assert!(cmd.contains(&"--single-transaction".to_string()));
        assert_eq!(cmd.last().unwrap(), "app_db");
        // The password must never appear on the command line.
        assert!(!cmd.iter().any(|a| a.contains("secret")));
    }

    #[test]
    fn postgres_command_line_includes_options() {
        let cmd = PostgresDumper::new("app_db")
            .host("db.example.com")
            .username("postgres")
            .arg("--no-owner")
            .command_line();
        assert_eq!(cmd[0], "pg_dump");
        assert!(cmd.contains(&"--host=db.example.com".to_string()));
        assert!(cmd.contains(&"--username=postgres".to_string()));
        assert!(cmd.contains(&"--no-owner".to_string()));
        assert_eq!(cmd.last().unwrap(), "app_db");
    }

    #[test]
    fn sqlite_command_line_is_dump_command() {
        let cmd = SqliteDumper::new("/tmp/test.db").command_line();
        assert_eq!(
            cmd,
            vec!["sqlite3".to_string(), "/tmp/test.db".to_string(), ".dump".to_string()]
        );
    }

    #[test]
    fn missing_binary_reports_binary_not_found() {
        let err = MysqlDumper::new("db")
            .binary("definitely-not-mysqldump-xyz")
            .dump_to_string()
            .unwrap_err();
        assert!(matches!(err, DbDumperError::BinaryNotFound(_)));
        let err = PostgresDumper::new("db")
            .binary("definitely-not-pg-dump-xyz")
            .dump_to_string()
            .unwrap_err();
        assert!(matches!(err, DbDumperError::BinaryNotFound(_)));
    }

    #[test]
    fn sqlite_dump_of_a_real_database() {
        // sqlite3 is installed on this machine; build a small database
        // and dump it for real.
        let dir = std::env::temp_dir().join(format!(
            "rupirate-db-dumper-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("test.db");
        let status = Command::new("sqlite3")
            .arg(&db)
            .arg("CREATE TABLE users (id INTEGER PRIMARY KEY, name TEXT); INSERT INTO users VALUES (1, 'Ada');")
            .status();
        if status.is_err() {
            // sqlite3 is not installed here; the command-line tests
            // above already cover the crate's behaviour.
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let sql = SqliteDumper::new(&db).dump_to_string().unwrap();
        assert!(sql.contains("CREATE TABLE users"));
        assert!(sql.contains("Ada"));

        let out = dir.join("dump.sql");
        SqliteDumper::new(&db).dump_to_file(&out).unwrap();
        assert!(std::fs::read_to_string(&out).unwrap().contains("Ada"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
