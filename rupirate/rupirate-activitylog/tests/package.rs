use laravel::testing::MakesConsoleRequests;
use laravel::Application;
use rupirate_activitylog::{ActivityLogServiceProvider, ActivityLogger};
use serde_json::json;

/// Minimal test application: testing env, in-memory SQLite, and the
/// activity log provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .refresh_database()
        .with_providers(|providers| {
            providers.add(ActivityLogServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn log_and_query_activities(app: Application) {
    let logger = app.resolve::<ActivityLogger>().await;

    let activity = logger
        .log("updated post")
        .performed_on("post", 7)
        .caused_by("user", 3)
        .with_properties(json!({ "attributes": { "title": "New" }, "old": { "title": "Old" } }))
        .event("updated")
        .save()
        .await
        .unwrap();

    assert_eq!(activity.description, "updated post");
    assert_eq!(activity.log_name.as_deref(), Some("default"));
    assert_eq!(activity.subject_type.as_deref(), Some("post"));
    assert_eq!(activity.subject_id, Some(7));
    assert_eq!(activity.causer_type.as_deref(), Some("user"));
    assert_eq!(activity.causer_id, Some(3));
    assert_eq!(activity.event.as_deref(), Some("updated"));
    assert_eq!(activity.attributes().unwrap()["title"], json!("New"));
    assert_eq!(activity.old().unwrap()["title"], json!("Old"));

    assert_eq!(logger.activities_for("post", 7, 10).await.unwrap().len(), 1);
    assert_eq!(logger.activities_for("post", 8, 10).await.unwrap().len(), 0);
    assert_eq!(logger.activities_by("user", 3, 10).await.unwrap().len(), 1);
    assert_eq!(logger.all(10).await.unwrap().len(), 1);
}

#[laravel::test(app = create)]
async fn log_with_changes_diff(app: Application) {
    let logger = app.resolve::<ActivityLogger>().await;
    let old = json!({ "title": "Old", "views": 1 })
        .as_object()
        .unwrap()
        .clone();
    let new = json!({ "title": "New", "views": 1 })
        .as_object()
        .unwrap()
        .clone();

    let activity = logger
        .log("updated post")
        .performed_on("post", 1)
        .with_changes(&old, &new)
        .save()
        .await
        .unwrap();

    assert_eq!(activity.attributes().unwrap()["title"], json!("New"));
    assert_eq!(activity.old().unwrap()["title"], json!("Old"));
    assert!(!activity.attributes().unwrap().contains_key("views"));
}

#[laravel::test(app = create)]
async fn clean_command_removes_old_entries(app: Application) {
    let logger = app.resolve::<ActivityLogger>().await;
    logger.log("recent").save().await.unwrap();
    // Nothing is older than the 365-day retention, so nothing is removed.
    app.command("activitylog:clean").await.assert_successful();
    assert_eq!(logger.all(10).await.unwrap().len(), 1);
    assert_eq!(logger.clean().await.unwrap(), 0);
}

#[laravel::test(app = create)]
async fn clean_deletes_rows_older_than_retention(app: Application) {
    let logger = app.resolve::<ActivityLogger>().await;
    logger.log("recent").save().await.unwrap();

    // Insert a row whose created_at is well past the default 365-day retention.
    let ancient = laravel::time::Timestamp::from_second(1_000_000).unwrap();
    laravel::db::query!(
        "INSERT INTO activity_log (log_name, description, subject_type, subject_id, causer_type, causer_id, properties, event, created_at, updated_at) VALUES ('default', 'ancient', NULL, NULL, NULL, NULL, NULL, NULL, {ancient}, {ancient})"
    )
    .insert()
    .await
    .unwrap();

    assert_eq!(logger.all(10).await.unwrap().len(), 2);
    assert_eq!(logger.clean().await.unwrap(), 1);
    let remaining = logger.all(10).await.unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].description, "recent");
}
