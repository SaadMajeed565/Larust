use std::collections::HashSet;
use std::sync::RwLock;

use laravel::db;

use crate::tags::{Tag, TagError, TagStore};

/// Row shape for reading tags back from the database.
#[derive(Debug, db::FromRow)]
struct TagRow {
    id: i64,
    name: String,
    slug: String,
    #[db(rename = "type")]
    tag_type: Option<String>,
}

impl From<TagRow> for Tag {
    fn from(row: TagRow) -> Self {
        Tag {
            id: row.id,
            name: row.name,
            slug: row.slug,
            tag_type: row.tag_type,
        }
    }
}

/// Row shape for reading taggings back from the database.
#[derive(Debug, db::FromRow)]
struct TaggingRow {
    taggable_type: String,
    taggable_id: i64,
}

/// In-memory tag store (per process). The default store.
#[derive(Debug, Default)]
pub struct InMemoryTagStore {
    inner: RwLock<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    tags: Vec<Tag>,
    taggings: HashSet<(String, i64, i64)>,
    next_id: i64,
}

impl InMemoryTagStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait::async_trait]
impl TagStore for InMemoryTagStore {
    async fn all_tags(&self, tag_type: Option<&str>) -> Result<Vec<Tag>, TagError> {
        let inner = self.inner.read().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .tags
            .iter()
            .filter(|t| tag_type.is_none_or(|ty| t.tag_type.as_deref() == Some(ty)))
            .cloned()
            .collect())
    }

    async fn find_tag(
        &self,
        slug: &str,
        tag_type: Option<&str>,
    ) -> Result<Option<Tag>, TagError> {
        let inner = self.inner.read().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .tags
            .iter()
            .find(|t| {
                t.slug == slug && tag_type.is_none_or(|ty| t.tag_type.as_deref() == Some(ty))
            })
            .cloned())
    }

    async fn find_or_create(
        &self,
        name: &str,
        slug: &str,
        tag_type: Option<&str>,
    ) -> Result<Tag, TagError> {
        if let Some(tag) = self.find_tag(slug, tag_type).await? {
            return Ok(tag);
        }
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        // Re-check under the write lock (another call may have created it).
        if let Some(tag) = inner.tags.iter().find(|t| {
            t.slug == slug && tag_type.is_none_or(|ty| t.tag_type.as_deref() == Some(ty))
        }) {
            return Ok(tag.clone());
        }
        inner.next_id += 1;
        let tag = Tag {
            id: inner.next_id,
            name: name.to_string(),
            slug: slug.to_string(),
            tag_type: tag_type.map(str::to_string),
        };
        inner.tags.push(tag.clone());
        Ok(tag)
    }

    async fn tags_for(
        &self,
        taggable_type: &str,
        taggable_id: i64,
    ) -> Result<Vec<Tag>, TagError> {
        let inner = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let tag_ids: HashSet<i64> = inner
            .taggings
            .iter()
            .filter(|(t, id, _)| t == taggable_type && *id == taggable_id)
            .map(|(_, _, tag_id)| *tag_id)
            .collect();
        Ok(inner
            .tags
            .iter()
            .filter(|t| tag_ids.contains(&t.id))
            .cloned()
            .collect())
    }

    async fn attach(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        tag_id: i64,
    ) -> Result<(), TagError> {
        self.inner
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .taggings
            .insert((taggable_type.to_string(), taggable_id, tag_id));
        Ok(())
    }

    async fn detach(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        tag_id: i64,
    ) -> Result<(), TagError> {
        self.inner
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .taggings
            .remove(&(taggable_type.to_string(), taggable_id, tag_id));
        Ok(())
    }

    async fn detach_all(&self, taggable_type: &str, taggable_id: i64) -> Result<(), TagError> {
        self.inner
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .taggings
            .retain(|(t, id, _)| !(t == taggable_type && *id == taggable_id));
        Ok(())
    }

    async fn taggables_for(&self, tag_id: i64) -> Result<Vec<(String, i64)>, TagError> {
        let inner = self.inner.read().unwrap_or_else(|e| e.into_inner());
        Ok(inner
            .taggings
            .iter()
            .filter(|(_, _, tid)| *tid == tag_id)
            .map(|(t, id, _)| (t.clone(), *id))
            .collect())
    }

    async fn delete_tag(&self, tag_id: i64) -> Result<(), TagError> {
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        inner.tags.retain(|t| t.id != tag_id);
        inner.taggings.retain(|(_, _, tid)| *tid != tag_id);
        Ok(())
    }

    async fn rename_tag(
        &self,
        tag_id: i64,
        name: &str,
        slug: &str,
    ) -> Result<Tag, TagError> {
        let mut inner = self.inner.write().unwrap_or_else(|e| e.into_inner());
        let tag = inner
            .tags
            .iter_mut()
            .find(|t| t.id == tag_id)
            .ok_or_else(|| TagError::NotFound(tag_id.to_string()))?;
        tag.name = name.to_string();
        tag.slug = slug.to_string();
        Ok(tag.clone())
    }
}

/// Database-backed tag store over the `tags` / `taggables` tables.
///
/// The tables must exist — register the package's migrations (done
/// automatically by the provider) and run `laravel migrate`.
#[derive(Debug, Default)]
pub struct DbTagStore;

impl DbTagStore {
    /// A database-backed store.
    pub fn new() -> Self {
        Self
    }

    async fn find_row(
        &self,
        slug: &str,
        tag_type: Option<&str>,
    ) -> Result<Option<Tag>, TagError> {
        let row = match tag_type {
            Some(t) => {
                db::query!("SELECT id, name, slug, type FROM tags WHERE slug = {slug} AND type = {t}")
                    .select_one_as::<TagRow>()
                    .await?
            }
            None => {
                db::query!("SELECT id, name, slug, type FROM tags WHERE slug = {slug}")
                    .select_one_as::<TagRow>()
                    .await?
            }
        };
        Ok(row.map(Tag::from))
    }
}

#[async_trait::async_trait]
impl TagStore for DbTagStore {
    async fn all_tags(&self, tag_type: Option<&str>) -> Result<Vec<Tag>, TagError> {
        let rows = match tag_type {
            Some(t) => {
                db::query!("SELECT id, name, slug, type FROM tags WHERE type = {t} ORDER BY name")
                    .select_as::<TagRow>()
                    .await?
            }
            None => {
                db::query!("SELECT id, name, slug, type FROM tags ORDER BY name")
                    .select_as::<TagRow>()
                    .await?
            }
        };
        Ok(rows.into_iter().map(Tag::from).collect())
    }

    async fn find_tag(
        &self,
        slug: &str,
        tag_type: Option<&str>,
    ) -> Result<Option<Tag>, TagError> {
        self.find_row(slug, tag_type).await
    }

    async fn find_or_create(
        &self,
        name: &str,
        slug: &str,
        tag_type: Option<&str>,
    ) -> Result<Tag, TagError> {
        if let Some(tag) = self.find_row(slug, tag_type).await? {
            return Ok(tag);
        }
        let tag_type = tag_type.map(str::to_string);
        db::query!("INSERT INTO tags (name, slug, type) VALUES ({name}, {slug}, {tag_type})")
            .insert()
            .await?;
        self.find_row(slug, tag_type.as_deref())
            .await?
            .ok_or_else(|| TagError::NotFound(slug.to_string()))
    }

    async fn tags_for(
        &self,
        taggable_type: &str,
        taggable_id: i64,
    ) -> Result<Vec<Tag>, TagError> {
        let rows = db::query!(
            "SELECT t.id, t.name, t.slug, t.type FROM tags t \
             JOIN taggables tg ON tg.tag_id = t.id \
             WHERE tg.taggable_type = {taggable_type} AND tg.taggable_id = {taggable_id} \
             ORDER BY t.name"
        )
        .select_as::<TagRow>()
        .await?;
        Ok(rows.into_iter().map(Tag::from).collect())
    }

    async fn attach(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        tag_id: i64,
    ) -> Result<(), TagError> {
        let existing = db::query!(
            "SELECT COUNT(*) FROM taggables WHERE tag_id = {tag_id} AND taggable_type = {taggable_type} AND taggable_id = {taggable_id}"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or(0);
        if existing == 0 {
            db::query!(
                "INSERT INTO taggables (tag_id, taggable_type, taggable_id) VALUES ({tag_id}, {taggable_type}, {taggable_id})"
            )
            .insert()
            .await?;
        }
        Ok(())
    }

    async fn detach(
        &self,
        taggable_type: &str,
        taggable_id: i64,
        tag_id: i64,
    ) -> Result<(), TagError> {
        db::query!(
            "DELETE FROM taggables WHERE tag_id = {tag_id} AND taggable_type = {taggable_type} AND taggable_id = {taggable_id}"
        )
        .delete()
        .await?;
        Ok(())
    }

    async fn detach_all(&self, taggable_type: &str, taggable_id: i64) -> Result<(), TagError> {
        db::query!(
            "DELETE FROM taggables WHERE taggable_type = {taggable_type} AND taggable_id = {taggable_id}"
        )
        .delete()
        .await?;
        Ok(())
    }

    async fn taggables_for(&self, tag_id: i64) -> Result<Vec<(String, i64)>, TagError> {
        let rows = db::query!(
            "SELECT taggable_type, taggable_id FROM taggables WHERE tag_id = {tag_id}"
        )
        .select_as::<TaggingRow>()
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| (r.taggable_type, r.taggable_id))
            .collect())
    }

    async fn delete_tag(&self, tag_id: i64) -> Result<(), TagError> {
        db::query!("DELETE FROM taggables WHERE tag_id = {tag_id}")
            .delete()
            .await?;
        db::query!("DELETE FROM tags WHERE id = {tag_id}")
            .delete()
            .await?;
        Ok(())
    }

    async fn rename_tag(
        &self,
        tag_id: i64,
        name: &str,
        slug: &str,
    ) -> Result<Tag, TagError> {
        db::query!("UPDATE tags SET name = {name}, slug = {slug} WHERE id = {tag_id}")
            .update()
            .await?;
        let row = db::query!(
            "SELECT id, name, slug, type FROM tags WHERE id = {tag_id}"
        )
        .select_one_as::<TagRow>()
        .await?
        .ok_or_else(|| TagError::NotFound(tag_id.to_string()))?;
        Ok(Tag::from(row))
    }
}
