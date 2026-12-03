//! The built-in webhook endpoint: `POST /stripe/webhook`.
//!
//! Stripe posts here. The handler reads the raw body (needed for signature
//! verification — a parsed body won't do), verifies the `Stripe-Signature`
//! header, and hands the webhook to the `Cashier` service, which parses it
//! and dispatches a [`WebhookReceived`](crate::webhook::WebhookReceived)
//! event for the app's listeners.
//!
//! A bad signature is a `400`; a missing webhook secret is a `500`, because
//! the endpoint can't verify anything without one. The route is registered
//! without a middleware group, so no CSRF token or session is involved.

use laravel::container::Inject;
use laravel::http::{Request, Response};

use crate::cashier::Cashier;

/// Receive a Stripe webhook at `POST /stripe/webhook`.
pub async fn stripe_webhook(
    cashier: Inject<Cashier>,
    request: Request,
) -> laravel::Result<Response> {
    let Some(payload) = request.content() else {
        return Err(laravel::abort_with(400, "the webhook has no body"));
    };
    let Some(signature) = request.header("Stripe-Signature") else {
        return Err(laravel::abort_with(
            400,
            "the webhook has no Stripe-Signature header",
        ));
    };
    cashier.handle_webhook(payload, signature).await?;
    Ok(Response::new("Received"))
}
