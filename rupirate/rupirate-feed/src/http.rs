//! The `GET /feed/{name}` handler.

use laravel::container::Inject;
use laravel::http::{Query, Response};
use laravel::routing::Params;

use crate::feed::FeedFormat;
use crate::registry::FeedRegistry;

/// `?format=rss|atom|json` on the feed URL.
#[laravel::query]
#[derive(Debug)]
pub struct FeedQuery {
    pub format: Option<String>,
}

/// Render a registered feed, or 404 when the name isn't registered.
pub async fn show_feed(
    Params(name): Params<String>,
    Query(query): Query<FeedQuery>,
    registry: Inject<FeedRegistry>,
) -> laravel::Result<Response> {
    let Some(feed) = registry.build(&name) else {
        laravel::abort!(404, "Feed not found.");
    };
    let format = FeedFormat::from_name(query.format.as_deref().unwrap_or("rss"));
    let (body, media_type) = feed.render(format);
    Ok(Response::new(body).with_header("content-type", format!("{media_type}; charset=utf-8")))
}
