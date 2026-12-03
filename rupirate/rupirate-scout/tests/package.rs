use laravel::config::database::ConnectionConfig;
use laravel::config::search::{EngineConfig, Search as SearchConfig};
use laravel::db::{self};
use laravel::http::client::{self, Request};
use laravel::model::{create, model};
use laravel::search::{self, Searchable};
use laravel::testing::MakesConsoleRequests;
use laravel::Application;
use serde_json::{json, Map, Value as Json};

use rupirate_scout::{
    CollectionEngine, Engine, Filter, MeilisearchEngine, Operator, Scout, ScoutServiceProvider,
    Searchable as ScoutSearchable, Sort, TypesenseEngine,
};

/// Minimal test application: testing env + the scout provider, sqlite in
/// memory, and the framework's search pointed at the `algolia` engine this
/// package registers.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SCOUT_DRIVER", "algolia"),
            ("ALGOLIA_APP_ID", "test-app"),
            ("ALGOLIA_API_KEY", "test-key"),
        ])
        .with_config(|config, _| {
            config.database.default = "app".into();
            config
                .database
                .add_connection("app", ConnectionConfig::new("sqlite::memory:"));
            config.set(SearchConfig {
                engine: EngineConfig::custom("algolia").into(),
                ..SearchConfig::default()
            });
        })
        .with_providers(|providers| {
            providers.add(ScoutServiceProvider);
        })
        .create()
}

#[model(searchable)]
pub struct Post {
    pub id: i64,
    #[search(weight = 3)]
    pub title: String,
    #[search]
    pub body: String,
    #[search(filterable)]
    pub published: bool,
    #[search(filterable, sortable)]
    pub rank: i64,
}

impl Searchable for Post {}

async fn create_posts_table() -> laravel::Result<()> {
    db::default_connection()?
        .schema()
        .create("posts", |table| {
            table.id();
            table.string("title");
            table.text("body");
            table.boolean("published");
            table.big_integer("rank");
        })
        .await
}

/// A plain value that is searchable through the standalone `Scout` service.
struct Article {
    id: i64,
    title: String,
    published: bool,
}

impl ScoutSearchable for Article {
    fn searchable_key(&self) -> Json {
        json!(self.id)
    }

    fn to_searchable_array(&self) -> Map<String, Json> {
        serde_json::from_value(json!({ "title": self.title, "published": self.published })).unwrap()
    }
}

fn sent_to(http: &client::HttpFake, method: &str, path: &str) -> Vec<Request> {
    http.sent()
        .into_iter()
        .filter(|request| request.method().as_str() == method && request.url().contains(path))
        .collect()
}

#[laravel::test(app = create)]
async fn scout_service_is_registered_on_the_configured_engine(app: Application) {
    let scout = app.resolve::<Scout>().await;
    assert_eq!(scout.driver(), "algolia");
    assert_eq!(scout.index_name("posts"), "posts");
}

#[laravel::test(app = create)]
async fn scout_indexes_and_searches_searchable_records(app: Application) {
    let scout = app.resolve::<Scout>().await;
    // The collection engine is the default in a fresh app, but this test app
    // configures Algolia; exercise the standalone layer on its own engine.
    let collection = CollectionEngine::new();
    let local = Scout::new(std::sync::Arc::new(collection), "", "collection");

    local
        .index_records(&[
            Article {
                id: 1,
                title: "Rust for web developers".into(),
                published: true,
            },
            Article {
                id: 2,
                title: "Go concurrency".into(),
                published: true,
            },
            Article {
                id: 3,
                title: "Rust drafts".into(),
                published: false,
            },
        ])
        .await
        .unwrap();

    let found = local
        .search("articles", "rust")
        .filter("published", Operator::Eq, true)
        .take(10)
        .get()
        .await
        .unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.keys(), [json!(1)]);

    local
        .delete_record(&Article {
            id: 1,
            title: String::new(),
            published: true,
        })
        .await
        .unwrap();
    let found = local.search("articles", "rust").get().await.unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.keys(), [json!(3)]);

    // The registered service resolves fine even though this test used a
    // local engine for the assertions.
    assert_eq!(scout.driver(), "algolia");
}

#[laravel::test(app = create)]
async fn algolia_framework_engine_searches_models(_app: Application) {
    let _http = client::fake()
        .with(
            "test-app-dsn.algolia.net/1/indexes/posts/query",
            json!({ "hits": [{ "objectID": 2 }, { "objectID": 1 }], "nbHits": 2 }),
        )
        .with("algolia.net/1/indexes/posts/batch", json!({ "taskID": 1 }))
        .prevent_stray_requests();

    create_posts_table().await.unwrap();
    search::without_syncing(async || {
        create!(Post {
            title: "Rust for web developers",
            body: "Ownership and borrowing",
            published: true,
            rank: 30,
        })
        .await?;
        create!(Post {
            title: "Go concurrency",
            body: "Channels compared with rust futures",
            published: true,
            rank: 10,
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    // Algolia returns the keys in its own order; the framework loads the
    // models for them.
    let found = Post::search("rust").get().await.unwrap();
    assert_eq!(found.iter().map(|post| post.id).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(found[0].title, "Go concurrency");
}

#[laravel::test(app = create)]
async fn algolia_framework_engine_syncs_a_created_model(_app: Application) {
    let http = client::fake()
        .with("algolia.net/1/indexes/posts/batch", json!({ "taskID": 1 }))
        .with(
            "test-app-dsn.algolia.net/1/indexes/posts/query",
            json!({ "hits": [], "nbHits": 0 }),
        )
        .prevent_stray_requests();

    create_posts_table().await.unwrap();
    create!(Post {
        title: "Rust tips",
        body: "Notes",
        published: true,
        rank: 1,
    })
    .await
    .unwrap();

    let upserts = sent_to(&http, "POST", "/1/indexes/posts/batch");
    assert_eq!(upserts.len(), 1);
    assert_eq!(
        upserts[0].json::<Json>().unwrap(),
        json!({ "requests": [{ "action": "updateObject", "body": {
            "objectID": 1, "title": "Rust tips", "body": "Notes", "published": true, "rank": 1
        }}]})
    );
    assert!(upserts[0]
        .header("x-algolia-application-id")
        .is_some_and(|value| value == "test-app"));
}

#[laravel::test(app = create)]
async fn meilisearch_driver_sends_scout_requests(app: Application) {
    let _ = app;
    let http = client::fake()
        .with(
            "meili.test/indexes/posts/search",
            json!({ "hits": [{ "objectID": 5 }], "totalHits": 1, "estimatedTotalHits": 1 }),
        )
        .with(
            "meili.test/indexes/posts/documents*",
            json!({ "taskUid": 1 }),
        )
        .prevent_stray_requests();

    let engine = MeilisearchEngine::new("http://meili.test", Some("secret".to_string()));
    engine
        .upsert(
            "posts",
            &[rupirate_scout::Document::new(
                5,
                serde_json::from_value(json!({ "title": "Rust tips" })).unwrap(),
            )],
        )
        .await
        .unwrap();
    let found = engine
        .search(
            "posts",
            "rust",
            &[Filter::new("published", Operator::Eq, true)],
            &[Sort::new("rank", true)],
            0,
            10,
        )
        .await
        .unwrap();
    assert_eq!(found.keys(), [json!(5)]);
    assert_eq!(found.total, 1);

    let searches = sent_to(&http, "POST", "/indexes/posts/search");
    assert_eq!(searches.len(), 1);
    assert_eq!(
        searches[0].json::<Json>().unwrap(),
        json!({
            "q": "rust",
            "filter": "published = true",
            "sort": ["rank:desc"],
            "hitsPerPage": 10,
            "page": 1,
            "attributesToRetrieve": ["objectID"],
        })
    );
}

#[laravel::test(app = create)]
async fn typesense_driver_indexes_and_searches(app: Application) {
    let _ = app;
    let http = client::fake()
        .with(
            "typesense.test:8108/collections/posts/documents/import*",
            "{\"success\":true}\n",
        )
        .with(
            "typesense.test:8108/collections/posts/documents/search",
            json!({ "hits": [{ "document": { "id": "7", "title": "Rust tips" } }], "found": 1 }),
        )
        .prevent_stray_requests();

    let engine = TypesenseEngine::new("typesense.test", 8108, "http", "key");
    engine
        .upsert(
            "posts",
            &[rupirate_scout::Document::new(
                "7",
                serde_json::from_value(json!({ "title": "Rust tips" })).unwrap(),
            )],
        )
        .await
        .unwrap();
    let found = engine
        .search("posts", "rust", &[], &[], 0, 10)
        .await
        .unwrap();
    assert_eq!(found.keys(), [json!("7")]);
    assert_eq!(found.total, 1);

    let searches = sent_to(&http, "POST", "/collections/posts/documents/search");
    assert_eq!(searches.len(), 1);
    assert_eq!(
        searches[0].json::<Json>().unwrap()["query_by"],
        json!("title")
    );
}

#[laravel::test(app = create)]
async fn scout_commands_report_and_flush(app: Application) {
    app.command("scout:status")
        .await
        .assert_successful()
        .assert_output_contains("Driver: algolia");

    let _http = client::fake()
        .with("algolia.net/1/indexes/posts/clear", json!({ "taskID": 1 }))
        .prevent_stray_requests();
    app.command("scout:flush posts")
        .await
        .assert_successful()
        .assert_output_contains("Flushed the `posts` index");
}

#[test]
fn engine_debug_redacts_api_keys() {
    // QA Phase 4: Debug must never print search-engine API keys.
    use rupirate_scout::{AlgoliaEngine, MeilisearchEngine};
    let algolia = AlgoliaEngine::new("test-app", "CANARY_ALGOLIA_KEY_12345");
    let debug = format!("{algolia:?}");
    assert!(
        !debug.contains("CANARY_ALGOLIA_KEY_12345"),
        "AlgoliaEngine Debug leaked the API key: {debug}"
    );
    let meili = MeilisearchEngine::new(
        "http://meili.test",
        Some("CANARY_MEILI_KEY_67890".to_string()),
    );
    let debug = format!("{meili:?}");
    assert!(
        !debug.contains("CANARY_MEILI_KEY_67890"),
        "MeilisearchEngine Debug leaked the API key: {debug}"
    );
}

#[test]
fn typesense_engine_debug_redacts_api_key() {
    let engine = TypesenseEngine::new("typesense.test", 8108, "http", "CANARY_TYPESENSE_KEY");
    let debug = format!("{engine:?}");
    assert!(
        !debug.contains("CANARY_TYPESENSE_KEY"),
        "TypesenseEngine Debug leaked the API key: {debug}"
    );
}

#[test]
fn algolia_settings_debug_redacts_api_key() {
    // QA Phase 4: AlgoliaSettings also derives Debug over a public api_key.
    use rupirate_scout::AlgoliaSettings;
    let settings = AlgoliaSettings {
        app_id: "test-app".to_string(),
        api_key: "CANARY_ALGOLIA_SETTINGS_KEY".to_string(),
    };
    let debug = format!("{settings:?}");
    assert!(
        !debug.contains("CANARY_ALGOLIA_SETTINGS_KEY"),
        "AlgoliaSettings Debug leaked the API key: {debug}"
    );
}
