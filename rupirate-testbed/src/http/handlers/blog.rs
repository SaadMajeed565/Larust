use laravel::prelude::*;
use laravel::view::View;
use rupirate_markdown::to_html;
use rupirate_schema_org::{Article, Thing};
use rupirate_translatable::HasTranslations;

use crate::models::Post;

/// Public blog index: latest published posts, paginated.
pub async fn index() -> laravel::Result<View> {
    let posts = Post::query()
        .filter(Post::status.eq("published"))
        .order_by(Post::published_at.desc())
        .paginate(10)
        .await?;
    Ok(view("blog.index", data! { posts }))
}

/// Public blog post page: markdown body rendered to HTML, JSON-LD in head.
pub async fn show(post: Post) -> laravel::Result<View> {
    let body_html = laravel::view::Html::raw(to_html(&post.body));
    let title_en = post
        .get_translation("title", "en", "en")
        .unwrap_or(&post.title)
        .to_owned();
    let schema = Article::new(&post.title)
        .description(post.excerpt.clone().unwrap_or_default())
        .author(Thing::new("Person").set("name", "Testbed Author"))
        .publisher(Thing::new("Organization").set("name", "Rupirate Testbed"))
        .to_script_tag();
    Ok(view("blog.show", data! { post, title_en, schema })
        .with_html("body_html", body_html))
}
