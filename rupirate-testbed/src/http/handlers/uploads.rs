use laravel::auth::Authenticated;
use laravel::http::{Json, UploadedFile};
use laravel::prelude::*;
use laravel::view::View;
use rupirate_image::{Format, ImageManager};
use rupirate_image_optimizer::OptimizerChain;
use rupirate_medialibrary::MediaLibrary;
use rupirate_spatie_image::Image as SpatieImage;
use serde_json::json;

use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct UploadPhoto {
    #[validate(image, max_kilobytes(2048))]
    pub photo: UploadedFile,
}

pub async fn form() -> View {
    view("uploads.form", ())
}

/// Upload a photo: Intervention-style resize, Spatie-style fit + grayscale,
/// optimizer chain, then store in the media library with conversions.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    media: Inject<MediaLibrary>,
    manager: Inject<ImageManager>,
    Valid(form): Valid<UploadPhoto>,
) -> laravel::Result<Json<serde_json::Value>> {
    let bytes = form
        .photo
        .bytes()
        .await
        .map_err(|e| laravel::Error::msg(e.to_string()))?;
    let file_name = form.photo.client_name().to_string();

    // Intervention-style: thumbnail 400x400, JPEG quality 85.
    let thumb = manager
        .read(&bytes)
        .map_err(|e| laravel::Error::msg(e.to_string()))?
        .thumbnail(400, 400);
    let thumb_bytes = manager
        .encode(&thumb, Some(Format::Jpeg { quality: 85 }))
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    // Spatie-style: fit 800x600 + grayscale, saved to a temp file.
    let tmp = std::env::temp_dir().join(format!("testbed-spatie-{}.jpg", user.id));
    SpatieImage::from_bytes(&bytes)
        .map_err(|e| laravel::Error::msg(e.to_string()))?
        .fit(800, 600)
        .grayscale()
        .save(&tmp)
        .map_err(|e| laravel::Error::msg(e.to_string()))?;

    // Optimizer chain (jpegoptim/pngquant/... when installed; skips missing).
    let chain = OptimizerChain::new();
    let report = chain.optimize(&tmp).ok();

    let record = media
        .add_media(
            "user",
            user.id,
            "avatars",
            "avatar",
            &file_name,
            &thumb_bytes,
            form.photo.content_type(),
        )
        .await?;
    let url = media.url(&record, Some("thumb"));

    // Queue the original file for media-library processing (the job re-adds
    // it to the "uploads" collection with thumb + preview conversions).
    let upload_path = std::env::temp_dir().join(format!("testbed-upload-{}-{file_name}", user.id));
    tokio::fs::write(&upload_path, &bytes).await?;
    crate::jobs::ProcessUpload {
        user_id: user.id,
        path: upload_path.to_string_lossy().into_owned(),
        file_name: file_name.clone(),
        mime_type: form.photo.content_type().map(|s| s.to_string()),
    }
    .dispatch()
    .await?;

    Ok(Json(json!({
        "media_id": record.id,
        "url": url,
        "thumb_bytes": thumb_bytes.len(),
        "optimized": report.map(|r| r.bytes_saved()),
    })))
}

/// List the signed-in user's media.
pub async fn index(
    Authenticated(user): Authenticated<User>,
    media: Inject<MediaLibrary>,
) -> laravel::Result<View> {
    let items = media.media_for("user", user.id, "avatars").await?;
    Ok(view("uploads.index", data! { items }))
}
