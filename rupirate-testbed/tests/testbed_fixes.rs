//! Regression tests for the post-QA testbed fixes (Worker C).
//!
//! Each test here failed on the pre-fix code (or guards the rewritten
//! handler's semantics) — see QA-REPORT.md findings M15, M16, M19, M20, L9.
//! M10 / M13 / L3 / L4 / L6 are verified live against the running server
//! instead: M10 and L4 are log-output behaviours, M13 is an APP_DEBUG
//! setting, L3 is framework JSON/Inertia echo behaviour, and L6 needs the
//! slow dump route (it trips the framework's 30s request timeout in
//! debug/test builds).

use app::models::{Post, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use rupirate_translatable::TranslatableFields;

async fn make_user() -> laravel::Result<User> {
    Ok(User::factory().create().await?)
}

async fn make_post(
    user_id: i64,
    title: &str,
    slug: &str,
    status: &str,
) -> laravel::Result<Post> {
    Ok(create!(Post {
        user_id,
        title: title.to_string(),
        slug: slug.to_string(),
        body: "body".to_string(),
        status: status.to_string(),
        translations: TranslatableFields::default(),
    })
    .await?)
}

/// M15: /api/posts filters/sorts/paginates at the database instead of
/// loading every published row. Behavioural guard for the rewrite: exact
/// totals, page slices, and the partial filter must all match the old
/// collection-based results.
#[laravel::test]
async fn api_posts_paginates_and_filters(app: Application) -> laravel::Result<()> {
    let user = make_user().await?;
    make_post(user.id, "Alpha Rust", "alpha-rust", "published").await?;
    make_post(user.id, "Beta Rust", "beta-rust", "published").await?;
    make_post(user.id, "Gamma Cooking", "gamma-cooking", "published").await?;
    make_post(user.id, "Delta Rust", "delta-rust", "draft").await?;

    // Partial filter matches only published Rust posts (draft excluded).
    let response = app
        .get("/api/posts?filter[q]=rust&page[size]=10")
        .await;
    response.assert_ok();
    response.assert_json_path("total", 2);
    response.assert_json_path("per_page", 10);

    // Explicit sort + page slice: page 2 of size 2 over 3 published posts.
    let response = app
        .get("/api/posts?sort=-id&page[number]=2&page[size]=2")
        .await;
    response.assert_ok();
    response.assert_json_path("total", 3);
    response.assert_json_path("page", 2);
    response.assert_json_path("last_page", 2);
    response.assert_json_count_at("data", 1);
    response.assert_json_path("data.0.slug", "alpha-rust");

    // Exact title filter.
    let response = app
        .get("/api/posts?filter[title]=Beta%20Rust")
        .await;
    response.assert_ok();
    response.assert_json_path("total", 1);
    response.assert_json_path("data.0.slug", "beta-rust");
    Ok(())
}

/// M16: creating a post writes the post, its tags, and its activity entry
/// together. Guards the transactional rewrite of the store handler.
#[laravel::test]
async fn creating_a_post_writes_tags_and_activity(app: Application) -> laravel::Result<()> {
    let user = make_user().await?;
    let response = app
        .post("/posts")
        .acting_as(&user)
        .json(json!({
            "title": "Transactional Post",
            "body": "created inside one transaction",
            "status": "published",
        }))
        .await;
    response.assert_ok();
    let id = response.json()["id"].as_i64().expect("created post id");

    let shown = app.get(format!("/api/posts/{id}")).await;
    shown.assert_ok();
    shown.assert_json_path("activity_count", 1);
    let tags = shown.json()["tags"]
        .as_array()
        .expect("tags array")
        .iter()
        .filter_map(|t| t.as_str().map(str::to_string))
        .collect::<Vec<_>>();
    assert!(tags.contains(&"rust".to_string()), "tags: {tags:?}");
    assert!(tags.contains(&"laravel".to_string()), "tags: {tags:?}");
    Ok(())
}

/// M19: a duplicate post title must not 500 with leaked SQL — the slug is
/// uniquified instead.
#[laravel::test]
async fn duplicate_post_title_uniquifies_the_slug(app: Application) -> laravel::Result<()> {
    let user = make_user().await?;
    let body = json!({
        "title": "WorkerC Dup Title",
        "body": "first",
        "status": "published",
    });
    let first = app.post("/posts").acting_as(&user).json(body.clone()).await;
    first.assert_ok();
    first.assert_json_path("slug", "workerc-dup-title");

    let second = app.post("/posts").acting_as(&user).json(body).await;
    second.assert_ok();
    second.assert_json_path("slug", "workerc-dup-title-2");
    Ok(())
}

/// M19: an unknown post status is rejected instead of stored.
#[laravel::test]
async fn bogus_post_status_is_rejected(app: Application) -> laravel::Result<()> {
    let user = make_user().await?;
    let response = app
        .post("/posts")
        .acting_as(&user)
        .json(json!({
            "title": "WorkerC Bogus Status",
            "body": "x",
            "status": "bogus-status",
        }))
        .await;
    response.assert_status(422);
    Ok(())
}

/// M20: /admin/analytics renders (was 500: `p.page_views` vs `PageVisit.views`).
#[laravel::test]
async fn admin_analytics_renders(app: Application) -> laravel::Result<()> {
    let user = make_user().await?;
    app.get("/admin/analytics")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("Analytics");
    Ok(())
}

/// M20: /admin/settings renders (was 500: MiniJinja cannot unpack a
/// HashMap in `{% for key, value in all %}`).
/// NOTE: a setting is stored first — with an empty map the loop body never
/// runs and the page renders even before the fix.
#[laravel::test]
async fn admin_settings_renders(app: Application) -> laravel::Result<()> {
    let user = make_user().await?;
    let settings = app.resolve::<rupirate_settings::Settings>().await;
    settings.set("site.name", "Testbed").await?;
    app.get("/admin/settings")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("Settings")
        .assert_see("site.name");
    Ok(())
}

/// L9: a missing settings key is a 404, not a 200 with a null value.
#[laravel::test]
async fn missing_setting_key_is_404(app: Application) {
    app.get("/api/settings/no.such.key.xyz")
        .await
        .assert_status(404);
}

/// L9: the redirect rule also covers the trailing-slash form.
#[laravel::test]
async fn old_blog_with_trailing_slash_redirects(app: Application) {
    app.get("/old-blog/")
        .await
        .assert_redirect_to("/blog");
}

/// L9: the sitemap is seeded at boot, so it no longer starts empty.
#[laravel::test]
async fn sitemap_is_seeded_at_boot(app: Application) {
    app.get("/sitemap.xml")
        .await
        .assert_ok()
        .assert_see("/blog");
}
