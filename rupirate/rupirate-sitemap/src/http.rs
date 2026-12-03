use laravel::container::Inject;
use laravel::http::Response;

use crate::sitemap::Sitemap;

/// Serve the sitemap as XML.
pub async fn index(sitemap: Inject<Sitemap>) -> Response {
    Response::new(sitemap.to_xml()).with_header("content-type", "application/xml")
}
