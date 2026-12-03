//! Middleware: when a request 404s, check the redirect rules and
//! redirect instead.

use laravel::container::Inject;
use laravel::http::middleware;
use laravel::http::{IntoResponse, Next, Redirect, Request, Response};

use crate::redirector::Redirector;

/// Redirect a 404 to the rule's target when one matches the request path.
#[middleware]
pub async fn redirect_missing_pages(
    redirector: Inject<Redirector>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let path = request.path().to_string();
    let response = next.run(request).await;
    if response.status().as_u16() != 404 {
        return Ok(response);
    }
    let Some(redirect) = redirector.resolve(&path) else {
        return Ok(response);
    };
    let target = Redirect::to(redirect.to);
    let target = if redirect.status == 301 {
        target.permanent()
    } else {
        target
    };
    Ok(target.into_response())
}
