//! The honeypot middleware: reject spam submissions before the handler.

use std::collections::HashMap;

use laravel::container::Inject;
use laravel::http::{middleware, Next, Request, Response};

use crate::honeypot::Honeypot;

/// Reject form/JSON submissions that trip the honeypot: a filled
/// honeypot field, a missing or tampered time token, a submission
/// faster than a human could type, or a stale form. Attach to the
/// routes that accept form submissions:
///
/// ```ignore
/// route.post("/contact", contact::store).middleware(validate_honeypot);
/// ```
#[middleware]
pub async fn validate_honeypot(
    honeypot: Inject<Honeypot>,
    mut request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let method = request.method().as_str();
    if honeypot.enabled() && method != "GET" && method != "HEAD" {
        request.load_input().await?;
        // `Option<String>` values: an empty form field is converted to
        // null by the framework's input middleware, and a null can't
        // deserialize into a plain `String` — parsing into `String`
        // would fail the whole submission. Nulls are dropped here:
        // a null honeypot field is empty, a null time token is missing.
        let raw: HashMap<String, Option<String>> = request.parse().unwrap_or_default();
        let fields: HashMap<String, String> = raw
            .into_iter()
            .filter_map(|(k, v)| v.map(|v| (k, v)))
            .collect();
        if let Err(error) = honeypot.validate(&fields) {
            laravel::abort!(422, error.to_string());
        }
    }
    Ok(next.run(request).await)
}
