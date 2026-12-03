# rupirate-cashier

Subscriptions and billing for Laravel Rust: a fluent wrapper over the
Stripe HTTP API, in the shape of Laravel Cashier.

## Install

```toml
[dependencies]
rupirate-cashier = { path = "../rupirate/rupirate-cashier" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_cashier::CashierServiceProvider);
})
```

Set `STRIPE_SECRET` (`sk_test_...` / `sk_live_...`) and
`STRIPE_WEBHOOK_SECRET` (`whsec_...`) in the environment. The package
keeps no local subscription tables: Stripe is the source of truth, and the
structs in `models` are the Stripe objects themselves, with the status
helpers Cashier adds.

## Usage

```rust
use laravel::container::Inject;
use rupirate_cashier::Cashier;

// Subscribe a customer to a price.
let subscription = cashier.subscribe("cus_123", "price_monthly").await?;
assert!(subscription.active());

// Cancel at period end (grace period) or immediately.
let cancelled = cashier.cancel_subscription(&subscription.id, true).await?;
assert!(cancelled.on_grace_period());

// Swap price, change seats, resume.
let swapped = cashier.swap_price(&subscription, "price_yearly").await?;
let resumed = cashier.resume_subscription(&subscription.id).await?;

// Send a customer to Checkout, or to the billing portal.
let session = cashier.checkout(
    Some("cus_123"), "price_monthly", 1,
    "https://example.com/success", "https://example.com/cancel",
).await?;
// Redirect the customer to `session.url`.
let portal = cashier.billing_portal("cus_123", "https://example.com/account").await?;

// Invoices, newest first.
let invoices = cashier.invoices("cus_123", 10).await?;
```

A user model implements `Billable` to plug in:

```rust
use rupirate_cashier::Billable;

impl Billable for User {
    fn stripe_customer_id(&self) -> Option<&str> { self.stripe_id.as_deref() }
    fn billable_email(&self) -> Option<&str> { Some(&self.email) }
    fn billable_name(&self) -> Option<&str> { Some(&self.name) }
}

// Creates the Stripe customer from the record's email and name.
let customer = cashier.create_customer_for(&user).await?;
```

For calls this service doesn't wrap, use `cashier.client()` — a
`StripeClient` with the same key, over the same faked HTTP client.

## Subscription status

`Subscription` carries Stripe's status plus Cashier's helpers:

| Helper | Meaning |
|---|---|
| `active()` | Active or trialing — the customer has access |
| `on_trial()` | In its trial period |
| `cancelled()` | Status is cancelled |
| `on_grace_period()` | Cancelled at period end, but still paid up |
| `ended()` | Ended (or cancelled past its period end) |
| `past_due()` | Latest payment failed, Stripe retrying |
| `incomplete()` | First payment never completed |
| `has_price(id)` / `price_ids()` | What the subscription bills |

Money is in the currency's minor unit (cents for USD);
`Invoice::total_major()` divides by 100. Times are Unix seconds.

## Webhooks

The provider registers `POST /stripe/webhook` (no middleware group, so
no CSRF or session). Stripe posts there; the handler reads the raw body,
verifies the `Stripe-Signature` header with the endpoint secret, and the
`Cashier` service parses the event and dispatches it as a
`WebhookReceived` framework event:

```rust
use laravel::event::Listener;
use rupirate_cashier::{WebhookEvent, WebhookReceived};

#[listener(WebhookReceived)]
pub struct HandleSubscription;

impl HandleSubscription {
    pub async fn handle(&self, event: &WebhookReceived) -> laravel::Result<()> {
        if let WebhookEvent::SubscriptionDeleted(subscription) = &event.event {
            // Revoke access for `subscription.customer` ...
        }
        Ok(())
    }
}
```

Handled event types are typed (`CustomerCreated/Updated/Deleted`,
`SubscriptionCreated/Updated/Deleted`, `InvoicePaid`,
`InvoicePaymentFailed`, `CheckoutSessionCompleted`); anything else
arrives as `WebhookEvent::Unknown { kind, object }`, so no webhook is
dropped silently. A bad signature or stale timestamp is a `400`; a
missing webhook secret is a `500`, because the endpoint can't verify
anything without one. `verify_signature` and `verify_and_parse` are
public for apps that run their own endpoint.

## Configuration

| Env var | Default | What it does |
|---|---|---|
| `STRIPE_SECRET` | _(empty)_ | Stripe secret key |
| `STRIPE_WEBHOOK_SECRET` | _(empty)_ | Webhook endpoint secret (`whsec_...`) |
| `CASHIER_CURRENCY` | `usd` | Default currency |
| `CASHIER_WEBHOOK_TOLERANCE` | `300` | Max webhook timestamp age, in seconds |

## Commands

- `cashier:info` — show currency, whether the key and webhook secret
  are set, and the webhook endpoint. Secrets are never printed.

## Notes

- Stripe's API is form-encoded; every call sends the pinned API version
  `2025-08-27.basil` and the secret key as a Bearer token. A failed call
  surfaces Stripe's own error message (`Stripe (card_error): Your card
  was declined.`).
- All Stripe calls go through the framework's HTTP client, so
  `client::fake()` intercepts them in tests.
- Paddle is not included: this package is the Stripe path (Cashier's
  default). A Paddle gateway would be a second client of the same shape.
