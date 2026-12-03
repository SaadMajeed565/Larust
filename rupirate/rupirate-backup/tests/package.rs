use std::sync::atomic::{AtomicU64, Ordering};

use laravel::testing::MakesConsoleRequests;
use laravel::Application;
use rupirate_backup::{zip_entry_bytes, zip_entry_names, Backup, BackupServiceProvider};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Minimal test application: testing env, a fresh source + destination
/// per test, and the backup provider.
fn create() -> Application {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let base = std::env::temp_dir().join(format!("rupirate-backup-test-{n}"));
    // Remove leftovers from earlier runs so `list()` counts only this
    // test's backups.
    let _ = std::fs::remove_dir_all(&base);
    let source = base.join("source");
    std::fs::create_dir_all(source.join("sub")).unwrap();
    std::fs::write(source.join("a.txt"), b"hello").unwrap();
    std::fs::write(source.join("sub/b.txt"), b"world").unwrap();
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("BACKUP_SOURCES", source.to_string_lossy())
        .with_env("BACKUP_DESTINATION", base.join("backups").to_string_lossy())
        .with_env("BACKUP_INCLUDE_DATABASE", "false")
        .with_providers(|providers| {
            providers.add(BackupServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn backup_run_creates_a_zip(app: Application) {
    let backup = app.resolve::<Backup>().await;
    let result = backup.run().unwrap();
    assert_eq!(result.files, 2);
    assert!(result.size_bytes > 0);

    let names = zip_entry_names(&result.path).unwrap();
    assert!(names.contains(&"a.txt".to_string()));
    assert!(names.contains(&"sub/b.txt".to_string()));
    assert_eq!(
        zip_entry_bytes(&result.path, "sub/b.txt").unwrap(),
        b"world"
    );
    assert_eq!(backup.list().len(), 1);
}

#[laravel::test(app = create)]
async fn backup_commands(app: Application) {
    app.command("backup:run").await.assert_successful();
    app.command("backup:list").await.assert_successful();
    app.command("backup:clean").await.assert_successful();
    let backup = app.resolve::<Backup>().await;
    assert_eq!(backup.list().len(), 1);
}

#[laravel::test(app = create)]
async fn clean_removes_only_old_backups(app: Application) {
    let backup = app.resolve::<Backup>().await;
    backup.run().unwrap();
    // Retention is 30 days, so a fresh backup survives cleaning.
    assert_eq!(backup.clean().unwrap(), 0);
    assert_eq!(backup.list().len(), 1);
}
