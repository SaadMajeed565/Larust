//! The `Cashier` service: the entry point apps use. It wraps a
//! [`StripeClient`] with the package's configuration and the fluent calls
//! Cashier is known for.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use laravel::cache;
use laravel::time::ExactDuration;
use serde_json::Value as Json;

use crate::config::CashierConfig;
use crate::models::{CheckoutSession, Customer, Invoice, PortalSession, Subscription};
use crate::stripe::{CheckoutOptions, ProrationBehavior, StripeClient};
use crate::webhook::{verify_signature, WebhookEvent, WebhookReceived};

/// How long a webhook stays claimed as "processing" while its listeners
/// run. A crash inside that window lets Stripe's retry re-dispatch the
/// event once the lease expires, instead of losing it for 7 days.
const PROCESSING_LEASE: Duration = Duration::from_secs(5 * 60);

/// How long a dispatched webhook's id is remembered, so Stripe's
/// retries (about 3 days) do not dispatch it twice.
const DEDUP_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Whether the "your cache store is not durable" warning has been
/// logged already this process. It is logged once, not on every
/// webhook, so a development app on the default store is not spammed.
static DEDUP_STORE_WARNED: AtomicBool = AtomicBool::new(false);

/// Billing for one application: customers, subscriptions, Checkout, the
/// billing portal, invoices, and webhooks, all on Stripe.
pub struct Cashier {
    client: StripeClient,
    config: CashierConfig,
}

impl Cashier {
    /// A `Cashier` on `client` with `config`.
    pub fn new(client: StripeClient, config: CashierConfig) -> Self {
        Self { client, config }
    }

    /// A `Cashier` from the package's config (secret key, webhook secret,
    /// currency, tolerance).
    pub fn from_config(config: &CashierConfig) -> Self {
        if config.webhook_secret.is_empty() {
            log::warn!(
                "cashier: no webhook secret is configured (STRIPE_WEBHOOK_SECRET is empty); the webhook endpoint will refuse every webhook with a 500 until one is set"
            );
        }
        Self::new(StripeClient::new(config.secret_key.clone()), config.clone())
    }

    /// A `Cashier` whose mutating Stripe calls all carry `key` as their
    /// `Idempotency-Key` header, instead of a fresh key per call. Build
    /// one per logical operation and retry through it: Stripe then
    /// returns the first attempt's result instead of running the
    /// operation twice.
    pub fn with_idempotency_key(&self, key: impl Into<String>) -> Self {
        Self {
            client: self.client.clone().with_idempotency_key(key),
            config: self.config.clone(),
        }
    }

    /// The underlying Stripe client, for calls this service doesn't wrap.
    pub fn client(&self) -> &StripeClient {
        &self.client
    }

    /// The default currency, such as `usd`.
    pub fn currency(&self) -> &str {
        &self.config.currency
    }

    /// Whether a Stripe secret key is configured at all.
    pub fn configured(&self) -> bool {
        self.client.has_key()
    }

    // -- Customers ---------------------------------------------------------

    /// Create a Stripe customer with an email and a name.
    pub async fn create_customer(
        &self,
        email: &str,
        name: Option<&str>,
    ) -> laravel::Result<Customer> {
        self.client.create_customer(email, name).await
    }

    /// Create a Stripe customer for a billable record, from its email and
    /// name. Fails when the record has no email.
    pub async fn create_customer_for(&self, billable: &impl Billable) -> laravel::Result<Customer> {
        let Some(email) = billable.billable_email() else {
            return Err(laravel::Error::msg(
                "the billable record has no email, so Stripe can't take it as a customer",
            ));
        };
        self.client
            .create_customer(email, billable.billable_name())
            .await
    }

    /// Retrieve a customer by id.
    pub async fn customer(&self, customer_id: &str) -> laravel::Result<Customer> {
        self.client.get_customer(customer_id).await
    }

    /// Update a customer's email and/or name.
    pub async fn update_customer(
        &self,
        customer_id: &str,
        email: Option<&str>,
        name: Option<&str>,
    ) -> laravel::Result<Customer> {
        self.client.update_customer(customer_id, email, name).await
    }

    /// Whether the billable record has a current subscription (active
    /// or trialing) on Stripe. `false` when it has no Stripe customer
    /// id, or no current subscription.
    pub async fn subscribed(&self, billable: &impl Billable) -> laravel::Result<bool> {
        Ok(self.subscription_for(billable).await?.is_some())
    }

    /// The billable record's current subscription (active or trialing),
    /// when it has one. `None` when it has no Stripe customer id, or
    /// no current subscription.
    pub async fn subscription_for(
        &self,
        billable: &impl Billable,
    ) -> laravel::Result<Option<Subscription>> {
        let Some(customer_id) = billable.stripe_customer_id() else {
            return Ok(None);
        };
        let subscriptions = self.client.list_subscriptions(customer_id, 10).await?;
        Ok(subscriptions
            .into_iter()
            .find(|subscription| subscription.active()))
    }

    // -- Subscriptions -----------------------------------------------------

    /// Subscribe `customer_id` to `price_id`, one seat, no trial.
    pub async fn subscribe(
        &self,
        customer_id: &str,
        price_id: &str,
    ) -> laravel::Result<Subscription> {
        self.client
            .create_subscription(customer_id, price_id, 1, None)
            .await
    }

    /// Subscribe `customer_id` to `price_id`, `quantity` seats, with a
    /// trial of `trial_days` days.
    pub async fn subscribe_with_trial(
        &self,
        customer_id: &str,
        price_id: &str,
        quantity: i64,
        trial_days: u32,
    ) -> laravel::Result<Subscription> {
        self.client
            .create_subscription(customer_id, price_id, quantity, Some(trial_days))
            .await
    }

    /// Retrieve a subscription by id.
    pub async fn subscription(&self, subscription_id: &str) -> laravel::Result<Subscription> {
        self.client.get_subscription(subscription_id).await
    }

    /// Cancel a subscription. With `at_period_end`, it stays active until
    /// the current period ends (a grace period); otherwise it ends now.
    pub async fn cancel_subscription(
        &self,
        subscription_id: &str,
        at_period_end: bool,
    ) -> laravel::Result<Subscription> {
        self.client
            .cancel_subscription(subscription_id, at_period_end)
            .await
    }

    /// Resume a subscription cancelled at period end, so it bills again.
    pub async fn resume_subscription(
        &self,
        subscription_id: &str,
    ) -> laravel::Result<Subscription> {
        self.client.resume_subscription(subscription_id).await
    }

    /// Swap a subscription to another price, prorating the change.
    pub async fn swap_price(
        &self,
        subscription: &Subscription,
        price_id: &str,
    ) -> laravel::Result<Subscription> {
        self.client
            .swap_subscription_price(subscription, price_id)
            .await
    }

    /// Swap one item of a subscription to another price, with the
    /// caller's proration choice.
    pub async fn swap_item_price(
        &self,
        subscription: &Subscription,
        item_id: &str,
        price_id: &str,
        proration: ProrationBehavior,
    ) -> laravel::Result<Subscription> {
        self.client
            .swap_subscription_price_for_item(subscription, item_id, price_id, proration)
            .await
    }

    /// Change how many seats a subscription bills.
    pub async fn set_quantity(
        &self,
        subscription: &Subscription,
        quantity: i64,
    ) -> laravel::Result<Subscription> {
        self.client
            .set_subscription_quantity(subscription, quantity)
            .await
    }

    /// Change one item's quantity, with the caller's proration choice.
    pub async fn set_item_quantity(
        &self,
        subscription: &Subscription,
        item_id: &str,
        quantity: i64,
        proration: ProrationBehavior,
    ) -> laravel::Result<Subscription> {
        self.client
            .set_subscription_quantity_for_item(subscription, item_id, quantity, proration)
            .await
    }

    // -- Checkout and the billing portal -----------------------------------

    /// Create a Checkout session for a subscription to `price_id`, sending
    /// the customer to `success_url` after paying or `cancel_url` if they
    /// back out. Returns the session; send the customer to its `url`.
    pub async fn checkout(
        &self,
        customer_id: Option<&str>,
        price_id: &str,
        quantity: i64,
        success_url: &str,
        cancel_url: &str,
    ) -> laravel::Result<CheckoutSession> {
        self.client
            .create_checkout_session(customer_id, price_id, quantity, success_url, cancel_url)
            .await
    }

    /// Create a Checkout session for a one-time payment of `price_id`.
    pub async fn checkout_payment(
        &self,
        customer_id: Option<&str>,
        price_id: &str,
        quantity: i64,
        success_url: &str,
        cancel_url: &str,
    ) -> laravel::Result<CheckoutSession> {
        self.client
            .create_payment_checkout_session(
                customer_id,
                price_id,
                quantity,
                success_url,
                cancel_url,
            )
            .await
    }

    /// Create a Checkout session with the caller's mode and
    /// promotion-code choice.
    pub async fn checkout_with_options(
        &self,
        customer_id: Option<&str>,
        price_id: &str,
        quantity: i64,
        success_url: &str,
        cancel_url: &str,
        options: CheckoutOptions,
    ) -> laravel::Result<CheckoutSession> {
        self.client
            .create_checkout_session_with_options(
                customer_id,
                price_id,
                quantity,
                success_url,
                cancel_url,
                options,
            )
            .await
    }

    /// Create a billing-portal session for `customer_id`, returning the
    /// customer to `return_url` when they leave the portal.
    pub async fn billing_portal(
        &self,
        customer_id: &str,
        return_url: &str,
    ) -> laravel::Result<PortalSession> {
        self.client
            .create_portal_session(customer_id, return_url)
            .await
    }

    // -- Invoices ----------------------------------------------------------

    /// List a customer's invoices, newest first.
    pub async fn invoices(&self, customer_id: &str, limit: u64) -> laravel::Result<Vec<Invoice>> {
        self.client.list_invoices(customer_id, limit).await
    }

    /// Retrieve one invoice by id.
    pub async fn invoice(&self, invoice_id: &str) -> laravel::Result<Invoice> {
        self.client.get_invoice(invoice_id).await
    }

    // -- Webhooks ----------------------------------------------------------

    /// Verify a webhook's signature, parse it, and dispatch it as a
    /// [`WebhookReceived`] framework event for the app's listeners. This is
    /// what the built-in `POST /stripe/webhook` route calls.
    ///
    /// A missing webhook secret is a 500: the endpoint refuses to verify
    /// anything without one. A verified payload with no event id is a
    /// 400: Stripe always sends one, and the dedup cannot work without
    /// it.
    ///
    /// Deduplication: Stripe retries delivery, so the same verified event
    /// must not be dispatched twice. The handler claims the event id in
    /// the default cache store with a short "processing" lease (5
    /// minutes), dispatches, then records it for 7 days. A crash during
    /// dispatch lets the lease expire, so Stripe's retry re-dispatches
    /// instead of losing the event. A duplicate delivery returns 200
    /// without dispatching. The dedup is only as durable as the cache
    /// store: it needs a durable shared store (`database` or `redis`).
    /// On the default `memory` store it is per-process and lost on
    /// restart, and on `discard` it cannot store anything, so the
    /// handler fails closed with a 500 instead of silently dropping
    /// the webhook. `cache:clear` also wipes dedup state, so a retry
    /// inside the 7-day window re-fires after a flush.
    pub async fn handle_webhook(
        &self,
        payload: &[u8],
        signature: &str,
    ) -> laravel::Result<WebhookEvent> {
        // An empty secret fails closed in `verify_signature` (500), before
        // any verification happens.
        verify_signature(
            payload,
            signature,
            &self.config.webhook_secret,
            self.config.webhook_tolerance,
        )?;
        let value: Json = serde_json::from_slice(payload)?;
        // The event id comes first, before parsing the object: a verified
        // payload with no id is malformed, whatever its object holds.
        let Some(event_id) = value
            .get("id")
            .and_then(Json::as_str)
            .filter(|id| !id.is_empty())
        else {
            log::warn!("cashier: verified webhook has no event id, rejecting it");
            return Err(laravel::abort_with(400, "a Stripe webhook needs an `id`"));
        };
        let event_id = event_id.to_owned();
        let event = WebhookEvent::from_json(&value)?;
        log::info!(
            "cashier: webhook received: {} (id {})",
            event.kind(),
            event_id
        );

        warn_about_nondurable_dedup_store();
        let key = format!("cashier:webhook:{event_id}");
        let lease = ExactDuration::from(PROCESSING_LEASE);
        if !cache::add(&key, "processing", lease).await? {
            // `add` returning false means the key is already there, or
            // the store never stores anything. Tell them apart: a
            // non-storing store (discard) must fail loudly, not silently
            // drop every webhook with a 200.
            if !cache::has(&key).await? {
                log::error!(
                    "cashier: the default cache store did not keep the webhook dedup key for {event_id}; refusing the webhook instead of dropping it silently (configure a durable shared cache store: database or redis)"
                );
                return Err(laravel::Error::msg(
                    "the webhook dedup store is not durable: configure a durable shared cache store (database or redis), never memory or discard",
                ));
            }
            log::info!("cashier: duplicate webhook {event_id}, dropping it");
            return Ok(event);
        }

        if let Err(error) = laravel::event::dispatch(WebhookReceived {
            event: event.clone(),
            id: Some(event_id.clone()),
        })
        .await
        {
            // The listener failed: forget the claim so Stripe's retry
            // re-fires, instead of marking a failed delivery as done.
            let _ = cache::forget(&key).await;
            log::warn!(
                "cashier: webhook {event_id} dispatch failed, the dedup claim was released so Stripe's retry re-fires: {error}"
            );
            return Err(error);
        }
        // The event dispatched: upgrade the short processing lease to
        // the full 7-day dedup window. If the store cannot be written,
        // the event was still dispatched, so log it and carry on: the
        // lease expires in minutes and a retry then re-dispatches.
        if let Err(error) = cache::put(&key, "done", ExactDuration::from(DEDUP_TTL)).await {
            log::warn!(
                "cashier: webhook {event_id} dispatched but the dedup key could not be stored for 7 days: {error}"
            );
        }
        Ok(event)
    }
}

/// Warn once per process when the default cache store cannot back the
/// webhook dedup durably. The store's name is usually its driver
/// (`memory`, `database`, `redis`, `discard`); an app that named a
/// durable store something else still gets the documentation, and a
/// `discard` store fails closed per webhook anyway (see
/// [`Cashier::handle_webhook`]).
fn warn_about_nondurable_dedup_store() {
    if DEDUP_STORE_WARNED.swap(true, Ordering::Relaxed) {
        return;
    }
    let name = cache::manager().default_store_name().to_owned();
    if name == "memory" || name == "discard" {
        log::warn!(
            "cashier: webhook dedup uses the default cache store ({name}), which does not persist across restarts or processes; use a durable shared store (database or redis) in production, or Stripe retries will re-fire webhooks"
        );
    }
}

/// A record that can be billed: usually the app's user model. The trait
/// only names the Stripe customer id and the contact details Stripe needs
/// to create one; the `Cashier` service does the billing.
pub trait Billable {
    /// The record's Stripe customer id, when it has one.
    fn stripe_customer_id(&self) -> Option<&str>;

    /// The email Stripe creates the customer with.
    fn billable_email(&self) -> Option<&str>;

    /// The name Stripe creates the customer with.
    fn billable_name(&self) -> Option<&str> {
        None
    }

    /// Whether the record already has a Stripe customer.
    fn has_stripe_id(&self) -> bool {
        self.stripe_customer_id().is_some()
    }
}
