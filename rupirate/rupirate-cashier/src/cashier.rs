//! The `Cashier` service: the entry point apps use. It wraps a
//! [`StripeClient`] with the package's configuration and the fluent calls
//! Cashier is known for.

use std::time::Duration;

use laravel::cache;
use laravel::time::ExactDuration;
use serde_json::Value as Json;

use crate::config::CashierConfig;
use crate::models::{CheckoutSession, Customer, Invoice, PortalSession, Subscription};
use crate::stripe::StripeClient;
use crate::webhook::{verify_and_parse, WebhookEvent, WebhookReceived};

/// Billing for one application: customers, subscriptions, Checkout, the
/// billing portal, invoices, and webhooks — all on Stripe.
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
        Self::new(StripeClient::new(config.secret_key.clone()), config.clone())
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

    // -- Webhooks ----------------------------------------------------------

    /// Verify a webhook's signature, parse it, and dispatch it as a
    /// [`WebhookReceived`] framework event for the app's listeners. This is
    /// what the built-in `POST /stripe/webhook` route calls.
    pub async fn handle_webhook(
        &self,
        payload: &[u8],
        signature: &str,
    ) -> laravel::Result<WebhookEvent> {
        let event = verify_and_parse(
            payload,
            signature,
            &self.config.webhook_secret,
            self.config.webhook_tolerance,
        )?;

        // Stripe retries delivery, so the same verified event must not be
        // dispatched twice. `cache::add` is atomic, which also stops two
        // concurrent retries from both running side effects.
        let value: Json = serde_json::from_slice(payload)?;
        let key = value
            .get("id")
            .and_then(Json::as_str)
            .filter(|id| !id.is_empty())
            .map(|id| format!("cashier:webhook:{id}"));
        if let Some(key) = &key {
            let ttl = ExactDuration::from(Duration::from_secs(7 * 24 * 60 * 60));
            if !cache::add(key, true, ttl).await? {
                return Ok(event);
            }
        }

        if let Err(error) = laravel::event::dispatch(WebhookReceived {
            event: event.clone(),
        })
        .await
        {
            if let Some(key) = &key {
                let _ = cache::forget(key).await;
            }
            return Err(error);
        }
        Ok(event)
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
