use laravel::auth::Authenticated;
use laravel::http::Json;
use laravel::prelude::*;
use rupirate_data::{Data, DataService, Rule, Rules};
use rupirate_passport::AccessToken;
use rupirate_sanctum::Sanctum;
use rupirate_scout::Scout;
use rupirate_settings::Settings;
use rupirate_translatable::HasTranslations;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::models::{Post, User};

/// API: who am I (Sanctum bearer token).
pub async fn me(Authenticated(user): Authenticated<User>) -> Json<serde_json::Value> {
    Json(json!({ "id": user.id, "name": user.name, "email": user.email }))
}

/// POST /tokens (session-authed): create a Sanctum personal access token.
/// The plaintext (`{id}|{secret}`) is shown once and cannot be recovered.
pub async fn create_token(
    sanctum: Inject<Sanctum>,
    Authenticated(user): Authenticated<User>,
) -> laravel::Result<Json<serde_json::Value>> {
    let token = sanctum
        .create_token(&user, "testbed", &["read", "write"], None)
        .await?;
    Ok(Json(json!({ "token": token.plain_text_token })))
}

/// GET /api/passport-me: identify the Passport bearer token. The route's
/// `authenticate_with_passport` middleware is NOT a request guard, so the
/// `Authenticated<User>` extractor cannot be used here — the token comes from
/// the request extension instead. Client-credentials tokens have no user.
pub async fn passport_me(request: Request) -> laravel::Result<Json<serde_json::Value>> {
    let token = request
        .extension::<AccessToken>()
        .ok_or_else(|| laravel::Error::msg("no passport token on the request"))?;
    Ok(Json(json!({
        "client_id": token.client_id,
        "user_id": token.user_id,
        "scopes": token.scopes,
    })))
}

#[laravel::query]
pub struct SearchQuery {
    #[default]
    pub q: String,
}

/// API: Scout search over posts (Meilisearch when running, collection otherwise).
pub async fn search(
    scout: Inject<Scout>,
    Query(params): Query<SearchQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    let results = scout.search("posts", &params.q).get().await?;
    Ok(Json(json!({ "q": params.q, "keys": results.keys() })))
}

/// A Spatie-data-style DTO, validated from JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatePostData {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub status: String,
}

impl Data for CreatePostData {
    fn rules() -> Rules {
        Rules::new()
            .field("title", [Rule::Required, Rule::MaxLength(255)])
            .field("body", [Rule::Required])
    }
}

/// API: decode + validate a post DTO from the request body (rupirate-data).
/// Note: the framework's default web/API middleware runs
/// ConvertEmptyStringsToNull, so an empty-string title arrives as JSON null
/// and decode fails — that is a client error (422), not a server error.
pub async fn data_demo(
    data: Inject<DataService>,
    request: Request,
) -> laravel::Result<Json<serde_json::Value>> {
    let value: serde_json::Value = request.parse()?;
    let dto = data
        .decode::<CreatePostData>(value)
        .map_err(|e| laravel::Error::new(422, e))?;
    let title_len = dto.title.len();
    Ok(Json(json!({ "ok": true, "title_len": title_len, "status": dto.status })))
}

/// Route params come via `Params<T>`, not a bare `String` (a bare String
/// binds the request body, which is empty on GET and produced an empty key).
#[derive(Deserialize)]
pub struct SettingsKey {
    pub key: String,
}

/// API: settings read/write (rupirate-settings).
/// L9: a missing key is a 404, not a 200 with a null value.
pub async fn settings_get(
    settings: Inject<Settings>,
    Params(path): Params<SettingsKey>,
) -> laravel::Result<Json<serde_json::Value>> {
    let key = path.key;
    let value = settings.get::<serde_json::Value>(&key).await?;
    let Some(value) = value else {
        laravel::abort!(404, "Setting not found.");
    };
    Ok(Json(json!({ "key": key, "value": value })))
}

/// API: list posts with their translations (rupirate-translatable).
pub async fn translated_posts() -> laravel::Result<Json<Vec<serde_json::Value>>> {
    let posts = Post::query()
        .filter(Post::status.eq("published"))
        .order_by(Post::id.desc())
        .limit(10)
        .get()
        .await?;
    let out = posts
        .iter()
        .map(|p| {
            json!({
                "id": p.id,
                "title": p.title,
                "title_fr": p.get_translation("title", "fr", "en"),
                "locales": p.translation_locales("title"),
            })
        })
        .collect();
    Ok(Json(out))
}
