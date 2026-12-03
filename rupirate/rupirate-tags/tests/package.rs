use laravel::Application;
use laravel::testing::MakesConsoleRequests;
use rupirate_tags::{HasTags, TagService, TagsConfig, TagsServiceProvider};

/// A model for `HasTags` tests.
struct Post {
    id: i64,
}

impl HasTags for Post {
    fn taggable_type(&self) -> &'static str {
        "posts"
    }

    fn taggable_id(&self) -> i64 {
        self.id
    }
}

/// Minimal test application: testing env + the tags provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(TagsServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn tag_service_is_registered(app: Application) {
    let service = app.resolve::<TagService>().await;
    assert!(service.all_tags(None).await.unwrap().is_empty());
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<TagsConfig>();
    assert_eq!(config.default_type, "");
}

#[laravel::test(app = create)]
async fn has_tags_trait_works_on_a_model(app: Application) {
    let service = app.resolve::<TagService>().await;
    let post = Post { id: 7 };
    post.attach_tags(&service, &["rust", "laravel"], None)
        .await
        .unwrap();
    let tags = post.tags(&service).await.unwrap();
    assert_eq!(tags.len(), 2);
    let changes = post.sync_tags(&service, &["rust"], None).await.unwrap();
    assert_eq!(changes.detached.len(), 1);
    assert_eq!(post.tags(&service).await.unwrap().len(), 1);
}

#[laravel::test(app = create)]
async fn tag_commands_create_list_and_delete(app: Application) {
    app.command("tags:create \"Laravel Rust\" --tag-type topic")
        .await
        .assert_successful()
        .assert_error_output_contains("Tag created");

    app.command("tags:list --tag-type topic")
        .await
        .assert_successful()
        .assert_output_contains("Laravel Rust")
        .assert_output_contains("laravel-rust");

    app.command("tags:delete laravel-rust --tag-type topic")
        .await
        .assert_successful()
        .assert_error_output_contains("Tag deleted");

    let service = app.resolve::<TagService>().await;
    assert!(service.all_tags(None).await.unwrap().is_empty());
}
