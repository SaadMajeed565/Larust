use laravel::auth::Authenticated;
use laravel::http::{Json, Request};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::view::View;
use rupirate_activitylog::{ActivityLogger, diff};
use rupirate_query_builder::{AllowedFilter, AllowedSort, Page, QueryBuilderService};
use rupirate_scout::Scout;
use rupirate_site_search::{Document, SiteSearch};
use rupirate_tags::{HasTags, TagService};
use serde_json::json;

use crate::models::{Post, User};

/// JSON list of published posts, Spatie-style query-builder filters/sorts.
pub async fn api_index(
    qb: Inject<QueryBuilderService>,
    request: Request,
) -> laravel::Result<Json<Page<Post>>> {
    let posts = Post::query()
        .filter(Post::status.eq("published"))
        .order_by(Post::published_at.desc())
        .get()
        .await?;
    let params = qb.from_request(&request);
    let page = qb
        .builder(posts)
        .allowed_filters([
            AllowedFilter::exact("title", |p: &Post| p.title.as_str()),
            AllowedFilter::partial("q", |p: &Post| p.title.as_str()),
            AllowedFilter::exact("status", |p: &Post| p.status.as_str()),
        ])
        .allowed_sorts([
            AllowedSort::by_key("id", |p: &Post| p.id),
            AllowedSort::by_key("title", |p: &Post| p.title.clone()),
        ])
        .paginate(&params);
    Ok(Json(page))
}

#[laravel::input(fills = Post)]
#[validate(authenticated)]
pub struct NewPost {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required)]
    pub body: String,
    #[validate(required, max_length(20))]
    pub status: String,
}

/// Create a post: logs the activity, tags it, indexes it for site search
/// and Scout (Meilisearch).
pub async fn store(
    Authenticated(user): Authenticated<User>,
    logger: Inject<ActivityLogger>,
    tags: Inject<TagService>,
    search: Inject<SiteSearch>,
    scout: Inject<Scout>,
    Valid(input): Valid<NewPost>,
) -> laravel::Result<Json<serde_json::Value>> {
    let slug = input
        .title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>();
    let post = create!(Post {
        user: &user,
        slug,
        translations: rupirate_translatable::TranslatableFields::default(),
        ..input
    })
    .await?;
    logger
        .log("created post")
        .performed_on("post", post.id)
        .caused_by("user", user.id)
        .event("created")
        .save()
        .await?;
    tags.attach_names("posts", post.id, &["rust", "laravel"], None)
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    search.index(Document::new(
        format!("post-{}", post.id),
        &post.title,
        &post.body,
        format!("/blog/{}", post.slug),
    ));
    scout.index_record(&post).await?;
    Ok(Json(json!({ "id": post.id, "slug": post.slug })))
}

/// Post detail (JSON): post + its tags + its activity entries.
pub async fn api_show(
    post: Post,
    tags: Inject<TagService>,
    logger: Inject<ActivityLogger>,
) -> laravel::Result<Json<serde_json::Value>> {
    let tag_list = post
        .tags(&tags)
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    let names: Vec<String> = tag_list.iter().map(|t| t.name.clone()).collect();
    let activities = logger.activities_for("post", post.id, 10).await?;
    Ok(Json(json!({
        "post": post,
        "tags": names,
        "activity_count": activities.len(),
    })))
}

/// Update a post's title/body, logging the diff.
#[laravel::input(fills = Post)]
#[validate(authenticated)]
pub struct EditPost {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required)]
    pub body: String,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    mut post: Post,
    logger: Inject<ActivityLogger>,
    Valid(input): Valid<EditPost>,
) -> laravel::Result<Json<serde_json::Value>> {
    let old = json!({ "title": post.title, "body": post.body });
    update!(post { ..input }).await?;
    let new = json!({ "title": post.title, "body": post.body });
    let old_map = old.as_object().unwrap().clone();
    let new_map = new.as_object().unwrap().clone();
    logger
        .log("updated post")
        .performed_on("post", post.id)
        .caused_by("user", user.id)
        .with_properties(diff(&old_map, &new_map))
        .event("updated")
        .save()
        .await?;
    Ok(Json(json!({ "id": post.id })))
}

/// Simple HTML form page for creating a post (MiniJinja).
pub async fn create_form() -> View {
    view("posts.create", ())
}
