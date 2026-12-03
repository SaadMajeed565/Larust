use laravel::auth::Authenticate;
use laravel::prelude::*;
use rupirate_passport::authenticate_with_passport;
use rupirate_sanctum::{CheckAbility, SanctumGuard};
use serde_json::json;

use crate::http::handlers::{api, posts};
use crate::models::User;

pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    // Public JSON API.
    route.get("/posts", posts::api_index);
    route.get("/posts/{post}", posts::api_show);
    route.post("/data-demo", api::data_demo);
    route.get("/search", api::search);
    route.get("/translated-posts", api::translated_posts);
    route.get("/settings/{key}", api::settings_get);

    // Sanctum bearer-token API.
    route
        .middleware(Authenticate::via::<SanctumGuard<User>>())
        .group(|route| {
            route.get("/me", api::me);
        });

    // Sanctum + ability check: creating posts needs the "write" ability.
    route
        .middleware(Authenticate::via::<SanctumGuard<User>>())
        .middleware(CheckAbility::new(["write"]))
        .group(|route| {
            route.post("/posts", posts::store);
        });

    // Passport bearer-token API.
    route
        .middleware(authenticate_with_passport)
        .group(|route| {
            route.get("/passport-me", api::passport_me);
        });
}
