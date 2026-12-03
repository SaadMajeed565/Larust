use std::future::Future;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::config::TagsConfig;

/// A tag: one row of the `tags` table.
///
/// This is a plain data struct, not the `#[model]` type — the service
/// layer works with it directly, in memory or over the database. For
/// typed ORM queries use [`crate::TagModel`] instead.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub slug: String,
    /// Tag type, e.g. `category`. `None` means untyped.
    pub tag_type: Option<String>,
}

/// Errors from tag operations.
#[derive(Debug, thiserror::Error)]
pub enum TagError {
    /// No tag with that id/slug exists.
    #[error("tag not found: {0}")]
    NotFound(String),
    /// A database (or other framework) error.
    #[error("database error: {0}")]
    Db(laravel::Error),
}

impl From<laravel::Error> for TagError {
    fn from(error: laravel::Error) -> Self {
        TagError::Db(error)
    }
}

/// What [`TagService::sync_names`] changed.
#[derive(Clone, Debug, Default)]
pub struct SyncChanges {
    /// Tags newly attached.
    pub attached: Vec<Tag>,
    /// Tags detached.
    pub detached: Vec<Tag>,
}

/// Turn a name into a URL-safe slug: `Laravel Rust` → `laravel-rust`.
pub fn slugify(name: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}

/// Storage for tags and taggings. Implement it to persist tags
/// (database, …); the defaults are in-memory and database-backed.
#[async_trait::async_trait]
pub trait TagStore: Send + Sync {
    /// All tags, optionally filtered by type.
    async fn all_tags(&self, tag_type: Option<&str>) -> Result<Vec<Tag>, TagError>;
    /// Find a tag by slug (and type, when given).
    async fn find_tag(&self, slug: &str, tag_type: Option<&str>) -> Result<Option<Tag>, TagError>;
    /// Find a tag by slug, or create it from the given name.
    async fn find_or_create(
        &self,
        name: &str,
        slug: &str,
        tag_type: Option<&str>,
    ) -> Result<Tag, TagError>;
    /// Tags attached to a (type, id) pair.
    async fn tags_for(&self, taggable_type: &str, taggable_id: i64) -> Result<Vec<Tag>, TagError>;
    /// Attach a tag to a (type, id) pair (no-op when already attached).
    async fn attach(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        tag_id: i64,
    ) -> Result<(), TagError>;
    /// Detach a tag from a (type, id) pair.
    async fn detach(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        tag_id: i64,
    ) -> Result<(), TagError>;
    /// Detach every tag from a (type, id) pair.
    async fn detach_all(&self, taggable_type: &str, taggable_id: i64) -> Result<(), TagError>;
    /// All (type, id) pairs a tag is attached to.
    async fn taggables_for(&self, tag_id: i64) -> Result<Vec<(String, i64)>, TagError>;
    /// Delete a tag and all its taggings.
    async fn delete_tag(&self, tag_id: i64) -> Result<(), TagError>;
    /// Rename a tag (its slug is recomputed).
    async fn rename_tag(&self, tag_id: i64, name: &str, slug: &str) -> Result<Tag, TagError>;
}

/// Tag any model.
///
/// Spatie Tags works with any model through the `taggables` table, so a
/// taggable is identified by its (type, id) pair — no fixed list of
/// parent types is needed (the framework's `#[morph_to_many]` would
/// require one).
#[derive(Clone)]
pub struct TagService {
    store: Arc<dyn TagStore>,
    default_type: String,
}

impl TagService {
    /// Build from the package config section (in-memory store).
    pub fn new(config: &TagsConfig) -> Self {
        Self::with_store(Arc::new(crate::stores::InMemoryTagStore::new()), config)
    }

    /// Build with a custom store (e.g. [`crate::stores::DbTagStore`]).
    pub fn with_store(store: Arc<dyn TagStore>, config: &TagsConfig) -> Self {
        Self {
            store,
            default_type: config.default_type.clone(),
        }
    }

    /// The type used when a call passes `None`.
    fn resolve_type<'a>(&'a self, tag_type: Option<&'a str>) -> Option<&'a str> {
        match tag_type {
            Some(t) => Some(t),
            None if self.default_type.is_empty() => None,
            None => Some(self.default_type.as_str()),
        }
    }

    /// Find a tag by name, creating it when it does not exist.
    pub async fn find_or_create(
        &self,
        name: &str,
        tag_type: Option<&str>,
    ) -> Result<Tag, TagError> {
        let slug = slugify(name);
        self.store
            .find_or_create(name, &slug, self.resolve_type(tag_type))
            .await
    }

    /// Find a tag by slug.
    pub async fn find_by_slug(
        &self,
        slug: &str,
        tag_type: Option<&str>,
    ) -> Result<Option<Tag>, TagError> {
        self.store.find_tag(slug, self.resolve_type(tag_type)).await
    }

    /// All tags, optionally filtered by type.
    pub async fn all_tags(&self, tag_type: Option<&str>) -> Result<Vec<Tag>, TagError> {
        self.store.all_tags(self.resolve_type(tag_type)).await
    }

    /// Tags attached to a (type, id) pair.
    pub async fn tags_for(
        &self,
        taggable_type: &str,
        taggable_id: i64,
    ) -> Result<Vec<Tag>, TagError> {
        self.store.tags_for(taggable_type, taggable_id).await
    }

    /// Attach tags by name (created on demand) to a (type, id) pair.
    /// Returns the attached tags.
    pub async fn attach_names(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        names: &[&str],
        tag_type: Option<&str>,
    ) -> Result<Vec<Tag>, TagError> {
        let mut attached = Vec::new();
        for name in names {
            let tag = self.find_or_create(name, tag_type).await?;
            self.store
                .attach(taggable_type, taggable_id, tag.id)
                .await?;
            attached.push(tag);
        }
        Ok(attached)
    }

    /// Attach existing tags to a (type, id) pair.
    pub async fn attach_tags(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        tags: &[Tag],
    ) -> Result<(), TagError> {
        for tag in tags {
            self.store
                .attach(taggable_type, taggable_id, tag.id)
                .await?;
        }
        Ok(())
    }

    /// Detach tags by name from a (type, id) pair.
    pub async fn detach_names(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        names: &[&str],
        tag_type: Option<&str>,
    ) -> Result<(), TagError> {
        for name in names {
            if let Some(tag) = self.find_by_slug(&slugify(name), tag_type).await? {
                self.store
                    .detach(taggable_type, taggable_id, tag.id)
                    .await?;
            }
        }
        Ok(())
    }

    /// Detach every tag from a (type, id) pair.
    pub async fn detach_all(&self, taggable_type: &str, taggable_id: i64) -> Result<(), TagError> {
        self.store.detach_all(taggable_type, taggable_id).await
    }

    /// Replace a (type, id) pair's tags with the given names, reporting
    /// what was attached and detached.
    pub async fn sync_names(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        names: &[&str],
        tag_type: Option<&str>,
    ) -> Result<SyncChanges, TagError> {
        let wanted: Vec<Tag> = {
            let mut tags = Vec::new();
            for name in names {
                tags.push(self.find_or_create(name, tag_type).await?);
            }
            tags
        };
        let current = self.store.tags_for(taggable_type, taggable_id).await?;
        let mut changes = SyncChanges::default();
        for tag in &wanted {
            if !current.iter().any(|t| t.id == tag.id) {
                self.store
                    .attach(taggable_type, taggable_id, tag.id)
                    .await?;
                changes.attached.push(tag.clone());
            }
        }
        for tag in &current {
            if !wanted.iter().any(|t| t.id == tag.id) {
                self.store
                    .detach(taggable_type, taggable_id, tag.id)
                    .await?;
                changes.detached.push(tag.clone());
            }
        }
        Ok(changes)
    }

    /// Delete a tag (and all its taggings) by slug.
    pub async fn delete_by_slug(&self, slug: &str, tag_type: Option<&str>) -> Result<(), TagError> {
        match self.find_by_slug(slug, tag_type).await? {
            Some(tag) => self.store.delete_tag(tag.id).await,
            None => Err(TagError::NotFound(slug.to_string())),
        }
    }

    /// Rename a tag by slug (its slug is recomputed from the new name).
    pub async fn rename_by_slug(
        &self,
        slug: &str,
        new_name: &str,
        tag_type: Option<&str>,
    ) -> Result<Tag, TagError> {
        match self.find_by_slug(slug, tag_type).await? {
            Some(tag) => {
                let new_slug = slugify(new_name);
                self.store.rename_tag(tag.id, new_name, &new_slug).await
            }
            None => Err(TagError::NotFound(slug.to_string())),
        }
    }

    /// Ids of a given type that have ANY of the named tags.
    pub async fn with_any_tags(
        &self,
        taggable_type: &str,
        names: &[&str],
        tag_type: Option<&str>,
    ) -> Result<Vec<i64>, TagError> {
        let mut ids = Vec::new();
        for name in names {
            if let Some(tag) = self.find_by_slug(&slugify(name), tag_type).await? {
                for (t, id) in self.store.taggables_for(tag.id).await? {
                    if t == taggable_type && !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
        }
        Ok(ids)
    }

    /// Ids of a given type that have ALL of the named tags.
    pub async fn with_all_tags(
        &self,
        taggable_type: &str,
        names: &[&str],
        tag_type: Option<&str>,
    ) -> Result<Vec<i64>, TagError> {
        let mut ids: Option<Vec<i64>> = None;
        for name in names {
            let mut found = Vec::new();
            if let Some(tag) = self.find_by_slug(&slugify(name), tag_type).await? {
                for (t, id) in self.store.taggables_for(tag.id).await? {
                    if t == taggable_type {
                        found.push(id);
                    }
                }
            }
            ids = Some(match ids {
                None => found,
                Some(keep) => keep.into_iter().filter(|id| found.contains(id)).collect(),
            });
        }
        Ok(ids.unwrap_or_default())
    }
}

/// Add tagging to your own models.
///
/// ```ignore
/// impl HasTags for Post {
///     fn taggable_type(&self) -> &'static str { "posts" }
///     fn taggable_id(&self) -> i64 { self.id }
/// }
/// ```
pub trait HasTags {
    /// The taggable type string, e.g. `"posts"`.
    fn taggable_type(&self) -> &'static str;
    /// The model's id.
    fn taggable_id(&self) -> i64;

    /// This model's tags.
    fn tags(&self, service: &TagService) -> impl Future<Output = Result<Vec<Tag>, TagError>> + Send
    where
        Self: Sync,
    {
        async move {
            service
                .tags_for(self.taggable_type(), self.taggable_id())
                .await
        }
    }

    /// Attach tags by name to this model.
    fn attach_tags(
        &self,
        service: &TagService,
        names: &[&str],
        tag_type: Option<&str>,
    ) -> impl Future<Output = Result<Vec<Tag>, TagError>> + Send
    where
        Self: Sync,
    {
        async move {
            service
                .attach_names(self.taggable_type(), self.taggable_id(), names, tag_type)
                .await
        }
    }

    /// Replace this model's tags with the given names.
    fn sync_tags(
        &self,
        service: &TagService,
        names: &[&str],
        tag_type: Option<&str>,
    ) -> impl Future<Output = Result<SyncChanges, TagError>> + Send
    where
        Self: Sync,
    {
        async move {
            service
                .sync_names(self.taggable_type(), self.taggable_id(), names, tag_type)
                .await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stores::InMemoryTagStore;

    fn service() -> TagService {
        TagService::with_store(
            Arc::new(InMemoryTagStore::new()),
            &TagsConfig {
                default_type: String::new(),
            },
        )
    }

    #[test]
    fn slugify_normalizes_names() {
        assert_eq!(slugify("Laravel Rust"), "laravel-rust");
        assert_eq!(slugify("  C++ & Rust!  "), "c-rust");
        assert_eq!(slugify("hello_world"), "hello-world");
        assert_eq!(slugify("already-slug"), "already-slug");
    }

    #[tokio::test]
    async fn attach_and_list_tags() {
        let service = service();
        let tags = service
            .attach_names("posts", 1, &["rust", "laravel"], None)
            .await
            .unwrap();
        assert_eq!(tags.len(), 2);
        let listed = service.tags_for("posts", 1).await.unwrap();
        assert_eq!(listed.len(), 2);
        assert!(service.tags_for("posts", 2).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn attach_is_idempotent() {
        let service = service();
        service
            .attach_names("posts", 1, &["rust"], None)
            .await
            .unwrap();
        service
            .attach_names("posts", 1, &["rust"], None)
            .await
            .unwrap();
        assert_eq!(service.tags_for("posts", 1).await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn sync_reports_changes() {
        let service = service();
        service
            .attach_names("posts", 1, &["rust", "laravel"], None)
            .await
            .unwrap();
        let changes = service
            .sync_names("posts", 1, &["rust", "php"], None)
            .await
            .unwrap();
        assert_eq!(changes.attached.len(), 1);
        assert_eq!(changes.attached[0].name, "php");
        assert_eq!(changes.detached.len(), 1);
        assert_eq!(changes.detached[0].name, "laravel");
        assert_eq!(service.tags_for("posts", 1).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn tags_are_scoped_by_type() {
        let service = service();
        service
            .attach_names("posts", 1, &["news"], Some("category"))
            .await
            .unwrap();
        service
            .attach_names("posts", 1, &["news"], Some("topic"))
            .await
            .unwrap();
        assert_eq!(service.all_tags(Some("category")).await.unwrap().len(), 1);
        assert_eq!(service.all_tags(Some("topic")).await.unwrap().len(), 1);
        assert_eq!(service.all_tags(None).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn with_any_and_all_tags() {
        let service = service();
        service
            .attach_names("posts", 1, &["rust", "web"], None)
            .await
            .unwrap();
        service
            .attach_names("posts", 2, &["rust"], None)
            .await
            .unwrap();
        service
            .attach_names("posts", 3, &["web"], None)
            .await
            .unwrap();
        let any = service
            .with_any_tags("posts", &["rust", "web"], None)
            .await
            .unwrap();
        assert_eq!(any.len(), 3);
        let all = service
            .with_all_tags("posts", &["rust", "web"], None)
            .await
            .unwrap();
        assert_eq!(all, vec![1]);
    }
}
