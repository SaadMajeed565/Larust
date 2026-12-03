//! Database-backed tag store tests (in-memory SQLite + migrations).
use std::sync::Arc;

use laravel::Application;
use rupirate_tags::{DbTagStore, TagService, TagsConfig, TagsServiceProvider};

/// Test application with a fresh in-memory SQLite database, migrated.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .refresh_database()
        .with_providers(|providers| {
            providers.add(TagsServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn db_store_attach_sync_and_scopes(app: Application) {
    let config = app.config().section::<TagsConfig>().clone();
    let service = TagService::with_store(Arc::new(DbTagStore::new()), &config);

    service
        .attach_names("posts", 1, &["rust", "web"], None)
        .await
        .unwrap();
    service
        .attach_names("posts", 2, &["rust"], None)
        .await
        .unwrap();

    let tags = service.tags_for("posts", 1).await.unwrap();
    assert_eq!(tags.len(), 2);

    // Attach is idempotent.
    service
        .attach_names("posts", 1, &["rust"], None)
        .await
        .unwrap();
    assert_eq!(service.tags_for("posts", 1).await.unwrap().len(), 2);

    let changes = service
        .sync_names("posts", 1, &["rust", "php"], None)
        .await
        .unwrap();
    assert_eq!(changes.attached.len(), 1);
    assert_eq!(changes.detached.len(), 1);

    let any = service
        .with_any_tags("posts", &["rust", "php"], None)
        .await
        .unwrap();
    assert_eq!(any.len(), 2);
    let all = service
        .with_all_tags("posts", &["rust", "php"], None)
        .await
        .unwrap();
    assert_eq!(all, vec![1]);

    // Tags survive a fresh service over the same database.
    let again = TagService::with_store(Arc::new(DbTagStore::new()), &config);
    assert_eq!(again.all_tags(None).await.unwrap().len(), 3);
    again.delete_by_slug("php", None).await.unwrap();
    assert_eq!(again.all_tags(None).await.unwrap().len(), 2);
}
