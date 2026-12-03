use laravel::auth::Authenticated;
use laravel::db;
use laravel::http::{Json, Request};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::view::View;
use rupirate_activitylog::{ActivityLogger, diff};
use rupirate_query_builder::{FilterValue, Page, QueryBuilderService, SortDir};
use rupirate_scout::Scout;
use rupirate_site_search::{Document, SiteSearch};
use rupirate_tags::{HasTags, TagService};
use serde_json::json;

use crate::models::{Post, User};

/// JSON list of published posts.
///
/// M15: filters, sorts, and pagination run at the database — the old code
/// loaded all 66,667 published rows and let the query-builder paginate the
/// in-memory collection (`GET /api/posts` p50 13.3s). The response shape is
/// unchanged (the query-builder `Page`), only the source of the rows.
pub async fn api_index(
    qb: Inject<QueryBuilderService>,
    request: Request,
) -> laravel::Result<Json<Page<Post>>> {
    let params = qb.from_request(&request);
    let per_page = params.page_size.unwrap_or(15).clamp(1, 100);
    let page = params.page_number.max(1);

    let mut query = Post::query().filter(Post::status.eq("published"));
    for value in params.filter_values("title") {
        match value {
            FilterValue::Single(v) => {
                query = query.filter(Post::title.eq(v.as_str()));
            }
            FilterValue::List(values) => {
                query = query.filter(Post::title.is_in(values.clone()));
            }
            FilterValue::Op { .. } => {}
        }
    }
    // An explicit status filter ANDs with the published base filter, as the
    // old collection filter did (so filter[status]=draft yields zero rows).
    for value in params.filter_values("status") {
        match value {
            FilterValue::Single(v) => {
                query = query.filter(Post::status.eq(v.as_str()));
            }
            FilterValue::List(values) => {
                query = query.filter(Post::status.is_in(values.clone()));
            }
            FilterValue::Op { .. } => {}
        }
    }
    for value in params.filter_values("q") {
        match value {
            FilterValue::Single(v) | FilterValue::Op { value: v, .. } => {
                query = query.filter(Post::title.contains(v.as_str()));
            }
            FilterValue::List(values) => {
                let conditions: Vec<_> = values
                    .iter()
                    .map(|v| Post::title.contains(v.as_str()))
                    .collect();
                if !conditions.is_empty() {
                    query = query.filter(db::any(conditions));
                }
            }
        }
    }

    let mut sorted = false;
    for (name, dir) in &params.sorts {
        let order = match (name.as_str(), dir) {
            ("id", SortDir::Asc) => Some(Post::id.asc()),
            ("id", SortDir::Desc) => Some(Post::id.desc()),
            ("title", SortDir::Asc) => Some(Post::title.asc()),
            ("title", SortDir::Desc) => Some(Post::title.desc()),
            _ => None,
        };
        if let Some(order) = order {
            query = query.order_by(order);
            sorted = true;
        }
    }
    if !sorted {
        query = query.order_by(Post::published_at.desc());
    }

    let total = query.count().await? as usize;
    let last_page = ((total as u32 + per_page - 1) / per_page).max(1);
    let page = page.clamp(1, last_page);
    let offset = ((page - 1) * per_page) as u64;
    let data = query
        .limit(per_page as u64)
        .offset(offset)
        .get()
        .await?;
    Ok(Json(Page {
        data,
        total,
        page,
        per_page,
        last_page,
        includes: Vec::new(),
    }))
}

#[laravel::input(fills = Post)]
#[validate(authenticated)]
pub struct NewPost {
    #[validate(required, max_length(255))]
    pub title: String,
    #[validate(required)]
    pub body: String,
    // M19: the status is an enum — an unknown value used to be accepted
    // and stored verbatim ("bogus-status").
    #[validate(required, one_of("draft", "published"))]
    pub status: String,
}

/// The slug for a title, uniquified against existing posts (M19: a
/// duplicate title used to 500 with the full SQL + connection internals in
/// the response instead of getting a suffixed slug).
async fn uniquify_slug(base: &str) -> laravel::Result<String> {
    if Post::query()
        .filter(Post::slug.eq(base))
        .first()
        .await?
        .is_none()
    {
        return Ok(base.to_string());
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base}-{n}");
        if Post::query()
            .filter(Post::slug.eq(candidate.as_str()))
            .first()
            .await?
            .is_none()
        {
            return Ok(candidate);
        }
        n += 1;
    }
}

/// Create a post: logs the activity, tags it, indexes it for site search
/// and Scout (Meilisearch).
///
/// M16: the post, its tags, and its activity entry are created inside one
/// transaction (retried on lock/deadlock), so a failure after the insert
/// can no longer leave a half-created post behind. Indexing is not
/// transactional and runs only after the commit.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    logger: Inject<ActivityLogger>,
    tags: Inject<TagService>,
    search: Inject<SiteSearch>,
    scout: Inject<Scout>,
    Valid(input): Valid<NewPost>,
) -> laravel::Result<Json<serde_json::Value>> {
    let base_slug = input
        .title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>();
    let title = input.title.clone();
    let body = input.body.clone();
    let status = input.status.clone();
    let post = db::transaction_with_attempts(3, async |_tx| {
        let slug = uniquify_slug(&base_slug).await?;
        let post = create!(Post {
            user: &user,
            slug,
            title: title.clone(),
            body: body.clone(),
            status: status.clone(),
            translations: rupirate_translatable::TranslatableFields::default(),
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
        Ok(post)
    })
    .await?;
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
