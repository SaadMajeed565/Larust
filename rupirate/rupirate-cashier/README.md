# rupirate-cashier

Subscriptions and billing for Laravel Rust: a fluent wrapper over the
Stripe HTTP API, in the shape of Laravel Cashier.

## Install

From crates.io:

```toml
[dependencies]
rupirate-cashier = "0.2.0"
```

From a local checkout of <https://github.com/SaadMajeed565/rupirate>:

```toml
[dependencies]
rupirate-cashier = { path = "../rupirate-cashier" }
```

Then register the provider:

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

## The example in this guide

We use one example through this whole guide: a SaaS app with a Pro
plan. One user, Ada, with id `42` and email `ada@example.com`. The Pro
plan bills monthly on the Stripe price `price_pro_monthly` ($20 a
month) and yearly on `price_pro_yearly`. Swap in your own names,
prices, and ids; the flow stays the same.

## Concepts

Five ideas carry the whole package. Learn them here and the rest of
this guide is just the details.

### Stripe is the source of truth

The package keeps no local subscription tables. When you need to know
whether Ada is subscribed, you ask Stripe, and the answer comes back
as a Stripe object: a `Customer`, a `Subscription`, an `Invoice`.
The structs in `models` are those Stripe objects themselves, with
the status helpers Cashier adds. There is no offline mode: without
a Stripe key every API call fails with a clear message.

### A customer is the Stripe record

A customer on Stripe is the record billing attaches to: `cus_...`.
Your app's user model plugs into it through the `Billable` trait,
which names the Stripe customer id and the contact details Stripe
needs to create one. Once Ada has a Stripe customer, every call
below takes that customer id.

### A subscription bills a price

A subscription ties a customer to a price, such as
`price_pro_monthly`, for a number of seats. It carries a status
(`active`, `trialing`, `past_due`, and the rest), and the status
helpers on `Subscription` answer the only question your app
usually asks: does this customer have access right now?

### A webhook tells you what changed

Stripe cannot tell your app when a payment fails or a
subscription ends unless you give it an address. The package
registers `POST /stripe/webhook` for that. Stripe posts there,
the package verifies the signature, and the event arrives in
your app as a `WebhookReceived` framework event for your
listeners. Your app never polls Stripe for changes.

### Money is in minor units

Amounts are in the currency's minor unit: cents for USD. An
invoice `total` of `2000` is $20.00. `Invoice::total_major()`
divides by 100 for display only; never feed its result into
arithmetic, because `f64` cannot represent most decimal amounts
exactly. Use the raw `total` for any math. Zero-decimal
currencies need the raw `total` too.

## The walkthrough

This is the whole flow, in six steps, with the example above.

### Step 1: get the Cashier service

```rust
use laravel::resolve;
use rupirate_cashier::Cashier;

let cashier = resolve::<Cashier>().await?;
```

The provider registered the service at install time, so
resolving it gives you the `Cashier` every step below uses.

### Step 2: make Ada a Stripe customer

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

Save `customer.id` on Ada's record, so `stripe_customer_id()`
returns it from then on. `create_customer_for` fails when the
record has no email, because Stripe cannot take a customer
without one.

### Step 3: subscribe Ada

The usual path is Checkout: Ada pays on Stripe's hosted page,
and Stripe creates the subscription.

```rust
let session = cashier.checkout(
    Some(&customer.id), "price_pro_monthly", 1,
    "https://example.com/success", "https://example.com/cancel",
).await?;
// Redirect Ada to `session.url`, the hosted Checkout page.
```

When the app itself creates the subscription (an admin, a
migration, a test), call `subscribe` directly instead:

```rust
let subscription = cashier.subscribe(&customer.id, "price_pro_monthly").await?;
assert!(subscription.active());
```

### Step 4: gate the Pro page

When Ada asks for a Pro page, ask Cashier:

```rust
// Does the record have a current subscription on Stripe?
let subscribed = cashier.subscribed(&user).await?;
if subscribed {
    // Ada may use the Pro pages.
}

let subscription = cashier.subscription_for(&user).await?;
```

`subscribed()` is `false` when Ada has no Stripe customer id,
or no current subscription. `subscription_for()` returns the
current subscription itself (active or trialing), or `None`.
Use it when the page needs more than a yes or no, for example
checking `subscription.has_price("price_pro_monthly")`.

### Step 5: listen for the webhook

Checkout created the subscription, but your app only learns
about it when Stripe posts to `POST /stripe/webhook`. Listen
for the event:

```rust
use laravel::event::{listener, Event};
use rupirate_cashier::{WebhookEvent, WebhookReceived};

#[listener]
pub async fn handle_subscription(event: Event<WebhookReceived>) -> laravel::Result<()> {
    if let WebhookEvent::SubscriptionDeleted(subscription) = &event.event {
        // Revoke access for `subscription.customer` ...
    }
    Ok(())
}
```

`SubscriptionCreated` confirms the subscription Checkout made.
`SubscriptionDeleted` is the one that revokes access. The
webhook section below lists every typed event and how delivery
is verified and deduplicated.

### Step 6: change the subscription

Ada upgrades to the yearly plan, then cancels, then changes
her mind:

```rust
// Swap price, change seats, resume.
let swapped = cashier.swap_price(&subscription, "price_pro_yearly").await?;

// Cancel at period end (grace period) or immediately.
let cancelled = cashier.cancel_subscription(&subscription.id, true).await?;
assert!(cancelled.on_grace_period());

let resumed = cashier.resume_subscription(&subscription.id).await?;
```

Cancelling at period end keeps Ada's access until the period
ends: that is the grace period, and `on_grace_period()` says
so. Cancelling immediately ends it now.

Ada can also manage billing herself. Send her to the billing
portal, or show her past invoices, newest first:

```rust
let portal = cashier.billing_portal(&customer.id, "https://example.com/account").await?;
// Redirect Ada to `portal.url`, the hosted billing portal.

let invoices = cashier.invoices(&customer.id, 10).await?;
```

For calls this service doesn't wrap, use `cashier.client()`: a
`StripeClient` with the same key, over the same faked HTTP client.

## Subscription status

`Subscription` carries Stripe's status plus Cashier's helpers:

| Helper | Meaning |
|---|---|
| `active()` | Active or trialing: the customer has access |
| `on_trial()` | In its trial period |
| `cancelled()` | Status is cancelled |
| `on_grace_period()` | Cancelled at period end, but still paid up |
| `ended()` | Ended (or cancelled past its period end) |
| `past_due()` | Latest payment failed, Stripe retrying |
| `incomplete()` | First payment never completed |
| `has_price(id)` / `price_ids()` | What the subscription bills |

A status Stripe added after this crate was written parses as
`SubscriptionStatus::Unknown` instead of failing the webhook. None of
the helpers treat it as current, so access stays off until the crate
learns the new status.

## Metadata

`Customer`, `Subscription`, `Invoice`, and `CheckoutSession` carry
Stripe's `metadata` map (`HashMap<String, String>`). It is the standard
place to store the local user id, so a webhook listener can correlate
an event without another Stripe call:

```rust
if let WebhookEvent::SubscriptionDeleted(subscription) = &event.event {
    let user_id = subscription.metadata.get("user_id");
}
```

Here `user_id` would be `"42"`, Ada's id. The app sets it when it
creates the customer or the subscription, and the listener reads
it back when the webhook arrives.

## Webhooks

The provider registers `POST /stripe/webhook` (no middleware group, so
no CSRF or session). Stripe posts there; the handler reads the raw body,
verifies the `Stripe-Signature` header with the endpoint secret, and the
`Cashier` service parses the event and dispatches it as a
`WebhookReceived` framework event.

Handled event types are typed (`CustomerCreated/Updated/Deleted`,
`SubscriptionCreated/Updated/Deleted`, `InvoicePaid`,
`InvoicePaymentFailed`, `CheckoutSessionCompleted`); anything else
arrives as `WebhookEvent::Unknown { kind, object }`, so no webhook is
dropped silently. A bad signature or stale timestamp is a `400`; a
missing webhook secret is a `500`, because the endpoint can't verify
anything without one; a verified payload with no event id is a `400`.
`verify_signature` and `verify_and_parse` are public for apps that run
their own endpoint.

The dispatched event carries the Stripe event id, so listeners can log
it or dedup on it themselves: `event.id` is `Some("evt_...")`.

### Deduplication, and the cache store it depends on

Stripe retries delivery, so the same verified event must not be
dispatched twice. The handler claims the event id in the **default
cache store** with a short "processing" lease (5 minutes), dispatches,
then records it for 7 days. A crash during dispatch lets the lease
expire, so Stripe's retry re-dispatches instead of losing the event.
A duplicate delivery returns 200 without dispatching. When a listener
fails, the claim is released, so Stripe's retry re-fires.

**The dedup is only as durable as the cache store.** It needs a durable
shared store: `database` or `redis` (`CACHE_STORE=database` or
`CACHE_STORE=redis`). Two stores must never back it:

- `memory` (the framework default): per-process and lost on restart, so
  a deploy or a second server re-fires every retried webhook. The crate
  logs a warning once per process when the default store is `memory`
  or `discard`.
- `discard`: stores nothing, so the handler refuses every webhook with
  a 500 instead of silently dropping it with a 200.

`cache:clear` also wipes dedup state: after a flush, any Stripe retry
inside the 7-day window re-fires. The webhook route is throttled (120
requests a minute per client IP, its own bucket); over-limit requests
get a 429, which Stripe retries.

## Idempotency keys

Every mutating Stripe call (POST, DELETE) sends an `Idempotency-Key`
header, so a lost response can be retried safely: Stripe returns the
first call's result instead of running the operation twice. Each call
gets a fresh key by default. For a safe app-level retry, build a client
with a fixed key once per logical operation and retry through it, so
every attempt carries the same key:

```rust
let keyed = cashier.with_idempotency_key("order_42_subscribe");
// Retrying this call reuses the key, so Stripe will not create a
// second subscription.
let subscription = keyed.subscribe(&customer.id, "price_pro_monthly").await?;
```

A fresh key per attempt does not deduplicate app-level retries: the
key must be the same across the attempts.

## Audit logging

The crate logs through the `log` facade. Webhook receipt (type and
event id), duplicate drops, dispatch failures, and verification
failures are logged; a missing webhook secret is logged as an error.
Secrets and payloads are never logged. To see the lines, configure a
logger in the app.

## Configuration

| Env var | Default | What it does |
|---|---|---|
| `STRIPE_SECRET` | _(empty)_ | Stripe secret key |
| `STRIPE_WEBHOOK_SECRET` | _(empty)_ | Webhook endpoint secret (`whsec_...`) |
| `CASHIER_CURRENCY` | `usd` | Default currency |
| `CASHIER_WEBHOOK_TOLERANCE` | `300` | Max webhook timestamp age, in seconds |

## Commands

- `cashier:info`: show currency, whether the key and webhook secret
  are set, the webhook tolerance, the webhook dedup store, and the
  webhook endpoint. Secrets are never printed.

## Limits

- Stripe is the source of truth: there are no local subscription
  tables, and no offline mode. Without a Stripe key every API call
  fails with a clear message.
- The webhook dedup lives in the default cache store, not a database
  table: it needs a durable shared store (see above), and
  `cache:clear` wipes it.
- `swap_price` and `set_quantity` change the subscription's first
  item; use `swap_item_price` / `set_item_quantity` for a specific
  item, with a `ProrationBehavior` of `CreateProrations` (the
  default), `None`, or `AlwaysInvoice`.
- Checkout validates that `success_url` and `cancel_url` are absolute
  `http(s)` URLs. Payment-mode Checkout is `checkout_payment`; for
  promotion codes use `checkout_with_options` with a
  `CheckoutOptions`.

## Notes

- Stripe's API is form-encoded; every call sends the pinned API version
  `2025-08-27.basil` and the secret key as a Bearer token. A failed call
  surfaces Stripe's own error message (`Stripe (card_error): Your card
  was declined.`).
- All Stripe calls go through the framework's HTTP client, so
  `client::fake()` intercepts them in tests.
- Paddle is not included: this package is the Stripe path (Cashier's
  default). A Paddle gateway would be a second client of the same shape.
