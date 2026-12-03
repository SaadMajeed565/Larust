use chrono::{DateTime, Utc};
use laravel::auth::Authenticated;
use laravel::http::Json;
use laravel::prelude::*;
use laravel::view::View;
use rupirate_cashier::{Billable, Cashier};
use rupirate_dompdf::Dompdf;
use rupirate_period::Period;
use serde_json::json;

use crate::models::{Invoice, Subscription, User};

impl Billable for User {
    fn stripe_customer_id(&self) -> Option<&str> {
        self.stripe_id.as_deref()
    }

    fn billable_email(&self) -> Option<&str> {
        Some(&self.email)
    }

    fn billable_name(&self) -> Option<&str> {
        Some(&self.name)
    }
}

/// List the signed-in user's invoices.
pub async fn invoices(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    let invoices = Invoice::query()
        .filter(Invoice::user_id.eq(user.id))
        .order_by(Invoice::id.desc())
        .get()
        .await?;
    Ok(view("billing.invoices", data! { invoices }))
}

/// Render one invoice as a PDF (rupirate-dompdf).
pub async fn invoice_pdf(
    Authenticated(user): Authenticated<User>,
    invoice: Invoice,
    pdf: Inject<Dompdf>,
) -> laravel::Result<Response> {
    if invoice.user_id != user.id {
        laravel::abort!(404);
    }
    let mut doc = pdf.load_view("invoices.show", &invoice)?;
    doc.download(&format!("invoice-{}.pdf", invoice.number))
}

/// Subscription page: current period as a rupirate-period.
pub async fn subscription(Authenticated(user): Authenticated<User>) -> laravel::Result<View> {
    let sub = Subscription::query()
        .filter(Subscription::user_id.eq(user.id))
        .filter(Subscription::status.eq("active"))
        .order_by(Subscription::id.desc())
        .first()
        .await?;
    let to_utc = |t: laravel::time::Timestamp| {
        DateTime::<Utc>::from_timestamp(t.as_second(), t.subsec_nanosecond() as u32).unwrap_or_default()
    };
    let period = sub
        .as_ref()
        .and_then(|s| Period::new(to_utc(s.current_period_start), to_utc(s.current_period_end)).ok());
    let period_days = period.as_ref().map(|p| p.duration().num_days());
    Ok(view("billing.subscription", data! { sub, period_days }))
}

/// Checkout via Cashier. Without a Stripe key this reports "not configured";
/// with a fake key the Stripe API call fails (api.stripe.com is unreachable
/// from this sandbox and the package has no base-URL override) — that
/// failure is itself the QA finding.
pub async fn checkout(
    Authenticated(user): Authenticated<User>,
    cashier: Inject<Cashier>,
) -> laravel::Result<Json<serde_json::Value>> {
    if !cashier.configured() {
        return Ok(Json(json!({
            "ok": false,
            "error": "stripe not configured (no STRIPE_SECRET)",
        })));
    }
    match cashier.create_customer_for(&user).await {
        Ok(customer) => Ok(Json(json!({ "ok": true, "customer_id": customer.id }))),
        Err(e) => Ok(Json(json!({ "ok": false, "error": e.to_string() }))),
    }
}
