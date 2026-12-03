use hmac::{Hmac, KeyInit, Mac};
use laravel::event;
use laravel::http::client::{self, Request};
use laravel::testing::{MakesConsoleRequests, MakesHttpRequests};
use laravel::Application;
use serde_json::{json, Value as Json};
use sha2::Sha256;

use rupirate_cashier::{
    Billable, Cashier, CashierServiceProvider, SubscriptionStatus, WebhookEvent, WebhookReceived,
};

/// Minimal test application: testing env + the cashier provider, with test
/// Stripe keys.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("STRIPE_SECRET", "sk_test_123"),
            ("STRIPE_WEBHOOK_SECRET", "whsec_test"),
            ("CASHIER_CURRENCY", "usd"),
        ])
        .with_providers(|providers| {
            providers.add(CashierServiceProvider);
        })
        .create()
}

fn subscription_json(status: &str, cancel_at_period_end: bool) -> Json {
    json!({
        "id": "sub_123",
        "customer": "cus_123",
        "status": status,
        "current_period_start": 1_700_000_000,
        "current_period_end": 1_702_600_000,
        "trial_start": null,
        "trial_end": null,
        "cancel_at_period_end": cancel_at_period_end,
        "canceled_at": null,
        "ended_at": null,
        "items": { "data": [{
            "id": "si_123",
            "price": { "id": "price_monthly", "unit_amount": 2000, "currency": "usd",
                       "recurring": { "interval": "month", "interval_count": 1 } },
            "quantity": 1,
        }]},
    })
}

/// Sign `payload` the way Stripe does, at the current time.
fn sign(payload: &[u8]) -> String {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let signed = format!("{timestamp}.{}", String::from_utf8_lossy(payload));
    let mut mac = Hmac::<Sha256>::new_from_slice(b"whsec_test").unwrap();
    mac.update(signed.as_bytes());
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("t={timestamp},v1={hex}")
}

struct User {
    stripe_id: Option<String>,
    email: String,
}

impl Billable for User {
    fn stripe_customer_id(&self) -> Option<&str> {
        self.stripe_id.as_deref()
    }

    fn billable_email(&self) -> Option<&str> {
        Some(&self.email)
    }

    fn billable_name(&self) -> Option<&str> {
        Some("Taylor")
    }
}

#[laravel::test(app = create)]
async fn cashier_service_is_registered(app: Application) {
    let cashier = app.resolve::<Cashier>().await;
    assert!(cashier.configured());
    assert_eq!(cashier.currency(), "usd");
}

#[laravel::test(app = create)]
async fn create_customer_and_subscribe(app: Application) {
    let _ = app;
    let http = client::fake()
        .with(
            "api.stripe.com/v1/customers",
            json!({ "id": "cus_123", "email": "taylor@example.com", "name": "Taylor", "created": 1_700_000_000 }),
        )
        .with("api.stripe.com/v1/subscriptions", subscription_json("active", false))
        .prevent_stray_requests();

    let cashier = Cashier::from_config(&rupirate_cashier::CashierConfig {
        secret_key: "sk_test_123".to_string(),
        webhook_secret: "whsec_test".to_string(),
        currency: "usd".to_string(),
        webhook_tolerance: 300,
    });
    let customer = cashier
        .create_customer_for(&User {
            stripe_id: None,
            email: "taylor@example.com".to_string(),
        })
        .await
        .unwrap();
    assert_eq!(customer.id, "cus_123");
    assert_eq!(customer.email.as_deref(), Some("taylor@example.com"));

    let subscription = cashier.subscribe("cus_123", "price_monthly").await.unwrap();
    assert_eq!(subscription.id, "sub_123");
    assert_eq!(subscription.status, SubscriptionStatus::Active);
    assert!(subscription.active());
    assert!(subscription.has_price("price_monthly"));

    http.assert_sent(|request: &Request| {
        request.has_header("authorization", "Bearer sk_test_123")
            && request.has_header("stripe-version", rupirate_cashier::stripe::API_VERSION)
    });
    let creates: Vec<Request> = http
        .sent()
        .into_iter()
        .filter(|request| request.url().contains("/v1/customers"))
        .collect();
    assert_eq!(creates.len(), 1);
    assert_eq!(creates[0].data()["email"], json!("taylor@example.com"));
}

#[laravel::test(app = create)]
async fn cancel_resume_and_swap(app: Application) {
    let _ = app;
    let _http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions/sub_123",
            subscription_json("active", true),
        )
        .prevent_stray_requests();

    let cashier = Cashier::from_config(&rupirate_cashier::CashierConfig {
        secret_key: "sk_test_123".to_string(),
        webhook_secret: "whsec_test".to_string(),
        currency: "usd".to_string(),
        webhook_tolerance: 300,
    });
    let cancelled = cashier.cancel_subscription("sub_123", true).await.unwrap();
    assert!(cancelled.on_grace_period());

    // The fake answers every call to the subscription with the same body, so
    // resume and swap assert on what was sent, not what came back.
    let http = client::fake()
        .with(
            "api.stripe.com/v1/subscriptions/sub_123",
            subscription_json("active", false),
        )
        .prevent_stray_requests();
    cashier.resume_subscription("sub_123").await.unwrap();
    let resumed: Vec<Request> = http
        .sent()
        .into_iter()
        .filter(|request| request.method().as_str() == "POST")
        .collect();
    assert_eq!(resumed[0].data()["cancel_at_period_end"], json!("false"));

    let subscription: rupirate_cashier::Subscription =
        serde_json::from_value(subscription_json("active", false)).unwrap();
    cashier
        .swap_price(&subscription, "price_yearly")
        .await
        .unwrap();
    let swaps: Vec<Request> = http
        .sent()
        .into_iter()
        .filter(|request| request.method().as_str() == "POST")
        .collect();
    assert_eq!(swaps[1].data()["items[0][price]"], json!("price_yearly"));
    assert_eq!(swaps[1].data()["items[0][id]"], json!("si_123"));
}

#[laravel::test(app = create)]
async fn checkout_and_portal_sessions(app: Application) {
    let _ = app;
    let _http = client::fake()
        .with(
            "api.stripe.com/v1/checkout/sessions",
            json!({ "id": "cs_123", "url": "https://checkout.stripe.com/pay/cs_123",
                    "customer": "cus_123", "subscription": null, "mode": "subscription" }),
        )
        .with(
            "api.stripe.com/v1/billing_portal/sessions",
            json!({ "id": "bps_123", "url": "https://billing.stripe.com/session/bps_123", "customer": "cus_123" }),
        )
        .prevent_stray_requests();

    let cashier = Cashier::from_config(&rupirate_cashier::CashierConfig {
        secret_key: "sk_test_123".to_string(),
        webhook_secret: "whsec_test".to_string(),
        currency: "usd".to_string(),
        webhook_tolerance: 300,
    });
    let session = cashier
        .checkout(
            Some("cus_123"),
            "price_monthly",
            1,
            "https://example.com/success",
            "https://example.com/cancel",
        )
        .await
        .unwrap();
    assert_eq!(
        session.url.as_deref(),
        Some("https://checkout.stripe.com/pay/cs_123")
    );

    let portal = cashier
        .billing_portal("cus_123", "https://example.com/account")
        .await
        .unwrap();
    assert_eq!(portal.url, "https://billing.stripe.com/session/bps_123");
}

#[laravel::test(app = create)]
async fn invoices_list_for_a_customer(app: Application) {
    let _ = app;
    let _http = client::fake()
        .with(
            "api.stripe.com/v1/invoices*",
            json!({ "data": [
                { "id": "in_1", "customer": "cus_123", "status": "paid",
                  "amount_due": 2000, "amount_paid": 2000, "total": 2000,
                  "currency": "usd", "created": 1_700_000_000 },
                { "id": "in_2", "customer": "cus_123", "status": "open",
                  "amount_due": 2000, "amount_paid": 0, "total": 2000,
                  "currency": "usd", "created": 1_700_100_000 },
            ]}),
        )
        .prevent_stray_requests();

    let cashier = Cashier::from_config(&rupirate_cashier::CashierConfig {
        secret_key: "sk_test_123".to_string(),
        webhook_secret: "whsec_test".to_string(),
        currency: "usd".to_string(),
        webhook_tolerance: 300,
    });
    let invoices = cashier.invoices("cus_123", 10).await.unwrap();
    assert_eq!(invoices.len(), 2);
    assert!(invoices[0].paid());
    assert!(invoices[1].open());
    assert_eq!(invoices[0].total_major(), 20.0);
}

#[laravel::test(app = create)]
async fn stripe_errors_surface_their_message(app: Application) {
    let _ = app;
    let _http = client::fake()
        .with(
            "api.stripe.com/v1/customers",
            client::response().status(402).json(
                json!({ "error": { "type": "card_error", "message": "Your card was declined." } }),
            ),
        )
        .prevent_stray_requests();

    let cashier = Cashier::from_config(&rupirate_cashier::CashierConfig {
        secret_key: "sk_test_123".to_string(),
        webhook_secret: "whsec_test".to_string(),
        currency: "usd".to_string(),
        webhook_tolerance: 300,
    });
    let error = cashier
        .create_customer("taylor@example.com", None)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("Your card was declined."));
}

#[laravel::test(app = create)]
async fn webhook_route_verifies_dispatches_and_rejects(app: Application) {
    let events = event::fake();
    let payload = br#"{"id":"evt_test_replay","type":"customer.subscription.deleted","data":{"object":{"id":"sub_123","customer":"cus_123","status":"canceled","current_period_start":1,"current_period_end":2,"items":{"data":[]}}}}"#;
    let signature = sign(payload);

    app.post("/stripe/webhook")
        .body(payload.to_vec())
        .header("content-type", "application/json")
        .header("Stripe-Signature", signature.clone())
        .await
        .assert_ok();

    events.assert_dispatched_times::<WebhookReceived>(1);
    let received = events.dispatched::<WebhookReceived>();
    assert!(matches!(
        received[0].event,
        WebhookEvent::SubscriptionDeleted(_)
    ));

    // Stripe retries must not dispatch the same verified event twice.
    app.post("/stripe/webhook")
        .body(payload.to_vec())
        .header("content-type", "application/json")
        .header("Stripe-Signature", signature)
        .await
        .assert_ok();
    events.assert_dispatched_times::<WebhookReceived>(1);

    // A forged signature is a 400 and dispatches nothing.
    app.post("/stripe/webhook")
        .body(payload.to_vec())
        .header("content-type", "application/json")
        .header("Stripe-Signature", "t=1,v1=00")
        .await
        .assert_status(400);
    events.assert_dispatched_times::<WebhookReceived>(1);
}

#[laravel::test(app = create)]
async fn cashier_info_command(app: Application) {
    app.command("cashier:info")
        .await
        .assert_successful()
        .assert_output_contains("Currency: usd")
        .assert_output_contains("Stripe key set: true")
        .assert_output_contains("Webhook endpoint: POST /stripe/webhook");
}

#[test]
fn stripe_client_debug_redacts_secret_key() {
    // QA Phase 4: Debug must never print the Stripe secret key.
    use rupirate_cashier::stripe::StripeClient;
    let client = StripeClient::new("sk_test_CANARY_SECRET_12345");
    let debug = format!("{client:?}");
    assert!(
        !debug.contains("sk_test_CANARY_SECRET_12345"),
        "StripeClient Debug leaked the secret key: {debug}"
    );
}
