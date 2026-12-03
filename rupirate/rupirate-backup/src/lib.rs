//! Backup — app and database backups to local disk.
//!
//! A `Backup` service zips the configured source paths (plus a SQLite
//! database dump) into a timestamped archive and prunes old archives,
//! in the shape of Spatie Backup.

pub mod backup;
pub mod commands;
pub mod config;
pub mod provider;

pub use backup::{zip_entry_bytes, zip_entry_names, Backup, BackupFile, BackupResult};
pub use config::BackupConfig;
pub use provider::BackupServiceProvider;
