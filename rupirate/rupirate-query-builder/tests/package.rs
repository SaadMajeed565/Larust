use laravel::container::Inject;
use laravel::http::{Json, Request};
use laravel::testing::MakesHttpRequests;
use laravel::Application;
use rupirate_query_builder::{
    AllowedFilter, AllowedSort, Page, QueryBuilderConfig, QueryBuilderService,
    QueryBuilderServiceProvider,
};

#[derive(Clone, Debug, serde::Serialize, PartialEq)]
struct Post {
    id: i64,
    title: String,
    votes: i64,
}

fn posts() -> Vec<Post> {
    vec![
        Post {
            id: 1,
            title: "Rust basics".into(),
            votes: 10,
        },
        Post {
            id: 2,
            title: "Laravel Rust".into(),
            votes: 42,
        },
        Post {
            id: 3,
            title: "Rust async".into(),
            votes: 7,
        },
    ]
}

async fn list_posts(qb: Inject<QueryBuilderService>, request: Request) -> Json<Page<Post>> {
    let params = qb.from_request(&request);
    let page = qb
        .builder(posts())
        .allowed_filters([
            AllowedFilter::exact("title", |p: &Post| p.title.as_str()),
            AllowedFilter::partial("q", |p: &Post| p.title.as_str()),
        ])
        .allowed_sorts([
            AllowedSort::by_key("id", |p: &Post| p.id),
            AllowedSort::by_key("votes", |p: &Post| p.votes),
        ])
        .paginate(&params);
    Json(page)
}

/// Minimal test application: testing env + the query-builder provider,
/// plus a demo `/posts` route using the service.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(QueryBuilderServiceProvider);
        })
        .with_services(|app| {
            app.routing().web(|route| {
                route.get("/posts", list_posts);
            });
        })
        .create()
}

#[laravel::test(app = create)]
async fn query_builder_service_is_registered(app: Application) {
    let qb = app.resolve::<QueryBuilderService>().await;
    assert_eq!(qb.default_page_size(), 15);
    assert_eq!(qb.max_page_size(), 100);
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<QueryBuilderConfig>();
    assert_eq!(config.default_page_size, 15);
    assert_eq!(config.max_page_size, 100);
}

#[laravel::test(app = create)]
async fn posts_route_filters_sorts_and_paginates(app: Application) {
    app.get("/posts?filter[q]=rust&sort=-votes&page[size]=2")
        .await
        .assert_ok()
        .assert_json_path("total", 3)
        .assert_json_path("per_page", 2)
        .assert_json_path("data.0.id", 2)
        .assert_json_path("data.1.id", 1);
}

#[laravel::test(app = create)]
async fn posts_route_exact_filter(app: Application) {
    app.get("/posts?filter[title]=Rust%20async")
        .await
        .assert_ok()
        .assert_json_path("total", 1)
        .assert_json_path("data.0.id", 3);
}
