use laravel::event::{Event, listener};
use rupirate_cashier::{WebhookEvent, WebhookReceived};
use rupirate_schedule_monitor::MonitoredTaskFailed;
use rupirate_suspicious_login::SuspiciousLoginDetected;
use tracing::{info, warn};

use crate::events::ExampleEvent;

#[listener]
pub async fn handle_example(event: Event<ExampleEvent>) {
    tracing::info!(id = event.id, "Example event received");
}

/// Log every verified Stripe webhook the cashier route dispatches.
/// Only the event type (and the IDs of the two modelled events) is logged:
/// logging the whole event (L4) wrote customer PII — e.g. the customer's
/// email on `customer.created` — into the server log.
#[listener]
pub async fn log_stripe_webhook(event: Event<WebhookReceived>) -> laravel::Result<()> {
    match &event.event {
        WebhookEvent::InvoicePaid(invoice) => {
            info!(invoice_id = invoice.id, "stripe webhook: invoice paid");
        }
        WebhookEvent::SubscriptionDeleted(sub) => {
            info!(subscription_id = sub.id, "stripe webhook: subscription deleted");
        }
        other => {
            info!(kind = other.kind(), "stripe webhook received");
        }
    }
    Ok(())
}

/// Log suspicious logins (the handler already records them).
#[listener]
pub async fn log_suspicious_login(event: Event<SuspiciousLoginDetected>) -> laravel::Result<()> {
    warn!(
        user_id = event.user_id,
        ip = event.ip,
        device = event.device,
        reason = event.reason,
        "suspicious login detected"
    );
    Ok(())
}

/// Log monitored scheduled-task failures.
#[listener]
pub async fn log_monitored_task_failure(event: Event<MonitoredTaskFailed>) -> laravel::Result<()> {
    warn!(task = event.name, error = ?event.error, "monitored task failed");
    Ok(())
}
