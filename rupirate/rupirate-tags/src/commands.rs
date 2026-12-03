use laravel::console::Console;
use laravel::container::Inject;

use crate::tags::{TagError, TagService};

/// List all tags, optionally filtered by type.
#[laravel::console::command("tags:list")]
pub async fn list(
    /// Only show tags of this type.
    #[arg(long)]
    tag_type: Option<String>,
    console: &mut Console,
    tags: Inject<TagService>,
) -> laravel::Result<()> {
    let all = tags
        .all_tags(tag_type.as_deref())
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    if all.is_empty() {
        console.line("No tags yet.");
        return Ok(());
    }
    let rows: Vec<[String; 3]> = all
        .iter()
        .map(|tag| {
            [
                tag.name.clone(),
                tag.slug.clone(),
                tag.tag_type.clone().unwrap_or_default(),
            ]
        })
        .collect();
    console.table(["Name", "Slug", "Type"], rows);
    Ok(())
}

/// Create a tag.
#[laravel::console::command("tags:create")]
pub async fn create(
    /// The tag name.
    name: String,
    /// The tag type.
    #[arg(long)]
    tag_type: Option<String>,
    console: &mut Console,
    tags: Inject<TagService>,
) -> laravel::Result<()> {
    let tag = tags
        .find_or_create(&name, tag_type.as_deref())
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    console.success(&format!("Tag created: {} ({})", tag.name, tag.slug));
    Ok(())
}

/// Delete a tag (and all its taggings).
#[laravel::console::command("tags:delete")]
pub async fn delete(
    /// The tag slug.
    slug: String,
    /// The tag type.
    #[arg(long)]
    tag_type: Option<String>,
    console: &mut Console,
    tags: Inject<TagService>,
) -> laravel::Result<()> {
    tags.delete_by_slug(&slug, tag_type.as_deref())
        .await
        .map_err(|e| match e {
            TagError::NotFound(slug) => laravel::Error::msg(format!("tag not found: {slug}")),
            other => laravel::Error::msg(other.to_string()),
        })?;
    console.success(&format!("Tag deleted: {slug}"));
    Ok(())
}
