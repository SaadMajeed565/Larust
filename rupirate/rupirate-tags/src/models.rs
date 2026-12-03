use laravel::model::model;
use laravel::time::Timestamp;

/// A tag. One row of the `tags` table.
#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub slug: String,
    /// Tag type, e.g. `category`. `None` means untyped.
    #[column("type")]
    pub tag_type: Option<String>,
    /// `Option` so rows inserted by raw SQL (without timestamps) still load.
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}
