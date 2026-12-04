//! The media library service: attach files to models, store them on disk,
//! generate image conversions, and look them up again.

use std::path::{Path, PathBuf};

use laravel::db;

use crate::config::MediaLibraryConfig;
use crate::media::{
    bytes_are_convertible_image, default_conversions, generate_conversion, is_image_mime,
    sanitize_file_name, Conversion, Media,
};

use std::io::{Error, ErrorKind};

fn disk_root(root: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    root.canonicalize()
}

/// Ensure `dir` exists as a real directory under `root`, not a symlink escape.
fn ensure_media_subdirectory(root: &Path, dir: &Path) -> std::io::Result<()> {
    if dir
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "media path is a symlink",
        ));
    }
    std::fs::create_dir_all(dir)?;
    let root_canon = disk_root(root)?;
    let dir_canon = dir.canonicalize()?;
    if !dir_canon.starts_with(&root_canon) {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "media path escapes disk root",
        ));
    }
    Ok(())
}

fn read_under_root(root: &Path, path: &Path) -> std::io::Result<Vec<u8>> {
    if path
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "refusing to read symlink",
        ));
    }
    let parent = path.parent().ok_or_else(|| {
        Error::new(ErrorKind::InvalidInput, "invalid media file path")
    })?;
    let root_canon = disk_root(root)?;
    let parent_canon = parent.canonicalize()?;
    if !parent_canon.starts_with(&root_canon) {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "media path escapes disk root",
        ));
    }
    std::fs::read(path)
}

/// Attach files to any model and generate image conversions for them.
///
/// Files live under `disk_root/<media id>/`, conversions under
/// `disk_root/<media id>/conversions/`, and one `media` row per file
/// records the owning model (`model_type` / `model_id`), the collection,
/// and the generated conversions.
pub struct MediaLibrary {
    root: PathBuf,
    url_prefix: String,
    disk: String,
    max_file_bytes: u64,
    conversions: Vec<Conversion>,
}

impl MediaLibrary {
    pub fn new(config: &MediaLibraryConfig) -> Self {
        Self {
            root: PathBuf::from(&config.disk_root),
            url_prefix: config.url_prefix.trim_end_matches('/').to_string(),
            disk: config.disk.clone(),
            max_file_bytes: config.max_file_bytes.max(1),
            conversions: default_conversions(),
        }
    }

    /// Replace the conversions generated for images (default: `thumb`
    /// 150x150 and `preview` 800x800).
    pub fn with_conversions(mut self, conversions: Vec<Conversion>) -> Self {
        self.conversions = conversions;
        self
    }

    pub fn conversions(&self) -> &[Conversion] {
        &self.conversions
    }

    fn media_dir(&self, id: i64) -> PathBuf {
        self.root.join(id.to_string())
    }

    fn conversions_dir(&self, id: i64) -> PathBuf {
        self.media_dir(id).join("conversions")
    }

    /// Attach a file to a model. `name` is the display name without
    /// extension; `file_name` is the stored file name (with extension).
    /// Image files get the configured conversions generated.
    /// The eight arguments are the media's identity; they mirror the
    /// public `add_media` API, so the too-many-arguments lint is
    /// allowed here by design.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_media(
        &self,
        model_type: &str,
        model_id: i64,
        collection: &str,
        name: &str,
        file_name: &str,
        bytes: &[u8],
        mime_type: Option<&str>,
    ) -> laravel::Result<Media> {
        if bytes.len() as u64 > self.max_file_bytes {
            return Err(laravel::Error::msg(format!(
                "media file exceeds the {} byte limit",
                self.max_file_bytes
            )));
        }
        // SECURITY (Phase 3): the stored file name is joined onto the
        // media directory — sanitize it to one segment first, so a
        // caller-supplied `../` can never escape the media root. The
        // sanitized name is what is stored in the database.
        let file_name = sanitize_file_name(file_name);
        let file_name = file_name.as_str();
        let size = bytes.len() as i64;
        let now = laravel::now().timestamp();
        let disk = &self.disk;
        let mime = mime_type.map(str::to_string);
        let id: Option<i64> = db::query!(
            "INSERT INTO media (model_type, model_id, collection_name, name, file_name, mime_type, disk, size, conversions, order_column, created_at, updated_at) VALUES ({model_type}, {model_id}, {collection}, {name}, {file_name}, {mime}, {disk}, {size}, '[]', 0, {now}, {now}) RETURNING id"
        )
        .insert_returning_id()
        .await?;
        let id = id.ok_or_else(|| laravel::Error::msg("media insert returned no id"))?;

        let dir = self.media_dir(id);
        if (|| -> std::io::Result<()> {
            ensure_media_subdirectory(&self.root, &dir)?;
            std::fs::write(dir.join(file_name), bytes)?;
            Ok(())
        })()
        .is_err()
        {
            // Roll back the DB row so a failed disk write cannot leave an
            // orphan media record pointing at a missing file.
            let _ = db::query!("DELETE FROM media WHERE id = {id}").delete().await;
            let _ = std::fs::remove_dir_all(self.media_dir(id));
            return Err(laravel::Error::msg("failed to store media file on disk"));
        }

        let mut made: Vec<String> = Vec::new();
        if is_image_mime(mime_type) && bytes_are_convertible_image(bytes) {
            ensure_media_subdirectory(&self.root, &self.conversions_dir(id))?;
            for conversion in &self.conversions {
                if let Ok(out) = generate_conversion(bytes, conversion) {
                    let path = self
                        .conversions_dir(id)
                        .join(conversion.file_name(file_name));
                    if std::fs::write(&path, out).is_ok() {
                        made.push(conversion.name.clone());
                    }
                }
            }
        }
        let conversions_json = serde_json::to_string(&made).unwrap_or_else(|_| "[]".to_string());
        db::query!("UPDATE media SET conversions = {conversions_json} WHERE id = {id}")
            .update()
            .await?;

        self.find(id)
            .await?
            .ok_or_else(|| laravel::Error::msg("media row disappeared after insert"))
    }

    /// All media of a model in a collection, in insertion order.
    pub async fn media_for(
        &self,
        model_type: &str,
        model_id: i64,
        collection: &str,
    ) -> laravel::Result<Vec<Media>> {
        db::query!(
            "SELECT id, model_type, model_id, collection_name, name, file_name, mime_type, disk, size, conversions, order_column, created_at, updated_at FROM media WHERE model_type = {model_type} AND model_id = {model_id} AND collection_name = {collection} ORDER BY order_column, id"
        )
        .select_as::<Media>()
        .await
    }

    /// The first media of a model in a collection, if any.
    pub async fn first_media(
        &self,
        model_type: &str,
        model_id: i64,
        collection: &str,
    ) -> laravel::Result<Option<Media>> {
        Ok(self.media_for(model_type, model_id, collection).await?.into_iter().next())
    }

    /// One media row by id.
    pub async fn find(&self, id: i64) -> laravel::Result<Option<Media>> {
        db::query!(
            "SELECT id, model_type, model_id, collection_name, name, file_name, mime_type, disk, size, conversions, order_column, created_at, updated_at FROM media WHERE id = {id}"
        )
        .select_one_as()
        .await
    }

    /// Delete a media row and its files from disk. Returns whether a row
    /// was deleted.
    pub async fn delete_media(&self, id: i64) -> laravel::Result<bool> {
        let deleted = db::query!("DELETE FROM media WHERE id = {id}").delete().await?;
        if deleted > 0 {
            let _ = std::fs::remove_dir_all(self.media_dir(id));
        }
        Ok(deleted > 0)
    }

    /// Public URL of a media file, or of one of its conversions.
    pub fn url(&self, media: &Media, conversion: Option<&str>) -> String {
        let file_name = sanitize_file_name(&media.file_name);
        match conversion {
            Some(name) => format!(
                "{}/{}/conversions/{}-{}",
                self.url_prefix,
                media.id,
                sanitize_file_name(name),
                file_name
            ),
            None => format!("{}/{}/{}", self.url_prefix, media.id, file_name),
        }
    }

    /// Read a stored file's bytes (original or conversion).
    pub fn read(&self, media: &Media, conversion: Option<&str>) -> std::io::Result<Vec<u8>> {
        let file_name = sanitize_file_name(&media.file_name);
        let path = match conversion {
            Some(name) => self
                .conversions_dir(media.id)
                .join(format!("{}-{}", sanitize_file_name(name), file_name)),
            None => self.media_dir(media.id).join(&file_name),
        };
        read_under_root(&self.root, &path)
    }

    /// Delete every media row and file. Returns the number of rows removed.
    pub async fn clear_all(&self) -> laravel::Result<i64> {
        let count = db::query!("SELECT COUNT(*) FROM media")
            .scalar::<i64>()
            .await?
            .unwrap_or(0);
        db::query!("DELETE FROM media").delete().await?;
        let _ = std::fs::remove_dir_all(&self.root);
        Ok(count)
    }

    /// Re-generate conversions for every stored image from its original.
    /// Returns the number of conversions (re)generated.
    pub async fn regenerate_conversions(&self) -> laravel::Result<usize> {
        let all = db::query!(
            "SELECT id, model_type, model_id, collection_name, name, file_name, mime_type, disk, size, conversions, order_column, created_at, updated_at FROM media"
        )
        .select_as::<Media>()
        .await?;
        let mut made = 0usize;
        for media in all {
            if !is_image_mime(media.mime_type.as_deref()) {
                continue;
            }
            let Ok(bytes) = self.read(&media, None) else {
                continue;
            };
            if !bytes_are_convertible_image(&bytes) {
                continue;
            }
            ensure_media_subdirectory(&self.root, &self.conversions_dir(media.id))?;
            let mut names: Vec<String> = Vec::new();
            for conversion in &self.conversions {
                if let Ok(out) = generate_conversion(&bytes, conversion) {
                    let path = self.conversions_dir(media.id).join(
                        conversion.file_name(&sanitize_file_name(&media.file_name)),
                    );
                    if std::fs::write(&path, out).is_ok() {
                        names.push(conversion.name.clone());
                        made += 1;
                    }
                }
            }
            let conversions_json = serde_json::to_string(&names).unwrap_or_else(|_| "[]".to_string());
            let id = media.id;
            db::query!("UPDATE media SET conversions = {conversions_json} WHERE id = {id}")
                .update()
                .await?;
        }
        Ok(made)
    }

    /// The directory media files are stored under (for tests / tooling).
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_sanitized_to_one_segment() {
        // SECURITY (Phase 3): add_media joins file_name onto the media
        // directory — a ../ in the name must not escape it.
        assert_eq!(sanitize_file_name("photo.png"), "photo.png");
        assert_eq!(sanitize_file_name("../../evil.png"), "evil.png");
        assert_eq!(sanitize_file_name("/etc/passwd"), "passwd");
        assert_eq!(sanitize_file_name("..\\evil.png"), "evil.png");
        assert_eq!(sanitize_file_name("a/b/c.png"), "c.png");
        assert_eq!(sanitize_file_name(""), "file");
        assert_eq!(sanitize_file_name(".."), "file");
        assert_eq!(sanitize_file_name("/"), "file");
        assert_eq!(sanitize_file_name("...png"), "...png");
        assert_eq!(sanitize_file_name("photo\0.exe.png"), "photo.exe.png");
        assert_eq!(sanitize_file_name("\0\0"), "file");
    }
}
