//! The Stripe API client: form-encoded calls to `https://api.stripe.com/v1`
//! through the framework's HTTP client, so `client::fake()` intercepts them
//! in tests.
//!
//! Stripe's API is form-encoded, not JSON: nested parameters use bracket
//! keys such as `items[0][price]`. Every call sends the secret key as a
//! Bearer token and asks for Stripe API version `2025-08-27.basil`.

use std::fmt;

use laravel::http::client::{self};
use serde::de::DeserializeOwned;
use serde_json::Value as Json;

use crate::models::{CheckoutSession, Customer, Invoice, PortalSession, Subscription};

/// The Stripe API version this client sends. Pinning it keeps Stripe from
/// changing the response shape under the package.
pub const API_VERSION: &str = "2025-08-27.basil";

/// A client for the Stripe API, authenticated with one secret key.
///
/// `Debug` is implemented by hand so the secret key is never printed:
/// a derived `Debug` would show the key.
#[derive(Clone)]
pub struct StripeClient {
    secret_key: String,
}

impl fmt::Debug for StripeClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StripeClient")
            .field("secret_key", &"[redacted]")
            .finish()
    }
}

impl StripeClient {
    /// A Stripe client authenticating with `secret_key`.
    pub fn new(secret_key: impl Into<String>) -> Self {
        Self {
            secret_key: secret_key.into(),
        }
    }

    /// Whether the client has a key at all. Calls without one fail at
    /// Stripe with a 401; check this first to fail with a clear message.
    pub fn has_key(&self) -> bool {
        !self.secret_key.is_empty()
    }

    fn request(&self, request: client::PendingRequest) -> client::PendingRequest {
        request
            .token(&self.secret_key)
            .header("Stripe-Version", API_VERSION)
    }

    fn url(&self, path: &str) -> String {
        format!("https://api.stripe.com/v1{path}")
    }

    fn require_key(&self) -> laravel::Result<()> {
        if self.secret_key.is_empty() {
            return Err(laravel::Error::msg(
                "no Stripe secret key is configured: set STRIPE_SECRET",
            ));
        }
        Ok(())
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> laravel::Result<T> {
        self.require_key()?;
        let request = client::get(self.url(path));
        let response = self.request(request).send().await?;
        let response = response.ensure_successful().map_err(stripe_error)?;
        Ok(response.json()?)
    }

    async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        form: Vec<(String, String)>,
    ) -> laravel::Result<T> {
        self.require_key()?;
        let request = client::post(self.url(path)).form(form);
        let response = self.request(request).send().await?;
        let response = response.ensure_successful().map_err(stripe_error)?;
        Ok(response.json()?)
    }

    async fn delete<T: DeserializeOwned>(&self, path: &str) -> laravel::Result<T> {
        self.require_key()?;
        let request = client::delete(self.url(path));
        let response = self.request(request).send().await?;
        let response = response.ensure_successful().map_err(stripe_error)?;
        Ok(response.json()?)
    }

    // -- Customers ---------------------------------------------------------

    /// Create a customer with an email and a name.
    pub async fn create_customer(
        &self,
        email: &str,
        name: Option<&str>,
    ) -> laravel::Result<Customer> {
        let mut form = vec![("email".to_string(), email.to_string())];
        if let Some(name) = name {
            form.push(("name".to_string(), name.to_string()));
        }
        self.post("/customers", form).await
    }

    /// Retrieve a customer by id.
    pub async fn get_customer(&self, customer_id: &str) -> laravel::Result<Customer> {
        self.get(&format!("/customers/{customer_id}")).await
    }

    /// Update a customer's email and/or name.
    pub async fn update_customer(
        &self,
        customer_id: &str,
        email: Option<&str>,
        name: Option<&str>,
    ) -> laravel::Result<Customer> {
        let mut form = Vec::new();
        if let Some(email) = email {
            form.push(("email".to_string(), email.to_string()));
        }
        if let Some(name) = name {
            form.push(("name".to_string(), name.to_string()));
        }
        self.post(&format!("/customers/{customer_id}"), form).await
    }

    // -- Subscriptions -----------------------------------------------------

    /// Create a subscription for `customer_id` on `price_id`, `quantity`
    /// seats, with an optional trial in days.
    pub async fn create_subscription(
        &self,
        customer_id: &str,
        price_id: &str,
        quantity: i64,
        trial_days: Option<u32>,
    ) -> laravel::Result<Subscription> {
        let mut form = vec![
            ("customer".to_string(), customer_id.to_string()),
            ("items[0][price]".to_string(), price_id.to_string()),
            ("items[0][quantity]".to_string(), quantity.to_string()),
        ];
        if let Some(days) = trial_days {
            form.push(("trial_period_days".to_string(), days.to_string()));
        }
        self.post("/subscriptions", form).await
    }

    /// Retrieve a subscription by id.
    pub async fn get_subscription(&self, subscription_id: &str) -> laravel::Result<Subscription> {
        self.get(&format!("/subscriptions/{subscription_id}")).await
    }

    /// Cancel a subscription. With `at_period_end`, it stays active until
    /// the current period ends; otherwise it ends immediately.
    pub async fn cancel_subscription(
        &self,
        subscription_id: &str,
        at_period_end: bool,
    ) -> laravel::Result<Subscription> {
        if at_period_end {
            self.post(
                &format!("/subscriptions/{subscription_id}"),
                vec![("cancel_at_period_end".to_string(), "true".to_string())],
            )
            .await
        } else {
            self.delete(&format!("/subscriptions/{subscription_id}"))
                .await
        }
    }

    /// Resume a subscription cancelled at period end: clear
    /// `cancel_at_period_end` so it bills again.
    pub async fn resume_subscription(
        &self,
        subscription_id: &str,
    ) -> laravel::Result<Subscription> {
        self.post(
            &format!("/subscriptions/{subscription_id}"),
            vec![("cancel_at_period_end".to_string(), "false".to_string())],
        )
        .await
    }

    /// Swap a subscription's price: replace its first item's price with
    /// `price_id`, keeping the quantity, and prorate the change.
    pub async fn swap_subscription_price(
        &self,
        subscription: &Subscription,
        price_id: &str,
    ) -> laravel::Result<Subscription> {
        let Some(item) = subscription.items.data.first() else {
            return Err(laravel::Error::msg(format!(
                "subscription `{}` has no items, so there is no price to swap",
                subscription.id
            )));
        };
        self.post(
            &format!("/subscriptions/{}", subscription.id),
            vec![
                ("items[0][id]".to_string(), item.id.clone()),
                ("items[0][price]".to_string(), price_id.to_string()),
                (
                    "proration_behavior".to_string(),
                    "create_prorations".to_string(),
                ),
            ],
        )
        .await
    }

    /// Change a subscription's quantity, keeping its price.
    pub async fn set_subscription_quantity(
        &self,
        subscription: &Subscription,
        quantity: i64,
    ) -> laravel::Result<Subscription> {
        let Some(item) = subscription.items.data.first() else {
            return Err(laravel::Error::msg(format!(
                "subscription `{}` has no items, so there is no quantity to set",
                subscription.id
            )));
        };
        self.post(
            &format!("/subscriptions/{}", subscription.id),
            vec![
                ("items[0][id]".to_string(), item.id.clone()),
                ("items[0][quantity]".to_string(), quantity.to_string()),
                (
                    "proration_behavior".to_string(),
                    "create_prorations".to_string(),
                ),
            ],
        )
        .await
    }

    // -- Checkout and the billing portal -----------------------------------

    /// Create a Checkout session for a subscription to `price_id`.
    pub async fn create_checkout_session(
        &self,
        customer_id: Option<&str>,
        price_id: &str,
        quantity: i64,
        success_url: &str,
        cancel_url: &str,
    ) -> laravel::Result<CheckoutSession> {
        let mut form = vec![
            ("mode".to_string(), "subscription".to_string()),
            ("line_items[0][price]".to_string(), price_id.to_string()),
            ("line_items[0][quantity]".to_string(), quantity.to_string()),
            ("success_url".to_string(), success_url.to_string()),
            ("cancel_url".to_string(), cancel_url.to_string()),
        ];
        if let Some(customer_id) = customer_id {
            form.push(("customer".to_string(), customer_id.to_string()));
        }
        self.post("/checkout/sessions", form).await
    }

    /// Create a billing-portal session for `customer_id`, returning the
    /// customer to `return_url` when they leave the portal.
    pub async fn create_portal_session(
        &self,
        customer_id: &str,
        return_url: &str,
    ) -> laravel::Result<PortalSession> {
        self.post(
            "/billing_portal/sessions",
            vec![
                ("customer".to_string(), customer_id.to_string()),
                ("return_url".to_string(), return_url.to_string()),
            ],
        )
        .await
    }

    // -- Invoices ----------------------------------------------------------

    /// List a customer's invoices, newest first.
    pub async fn list_invoices(
        &self,
        customer_id: &str,
        limit: u64,
    ) -> laravel::Result<Vec<Invoice>> {
        let path = format!("/invoices?customer={customer_id}&limit={limit}");
        let page: InvoicePage = self.get(&path).await?;
        Ok(page.data)
    }

    /// Retrieve one invoice by id.
    pub async fn get_invoice(&self, invoice_id: &str) -> laravel::Result<Invoice> {
        self.get(&format!("/invoices/{invoice_id}")).await
    }
}

/// A list response from Stripe: the objects under `data`.
#[derive(serde::Deserialize)]
struct InvoicePage {
    #[serde(default)]
    data: Vec<Invoice>,
}

/// Turn a Stripe error response into a readable error. Stripe answers a
/// failed call with `{"error": {"type": "...", "message": "..."}}`; surface
/// the message, with the type, instead of a bare status code.
fn stripe_error(error: client::Error) -> laravel::Error {
    if let Some(response) = error.response() {
        if let Ok(value) = response.json::<Json>() {
            let message = value
                .get("error")
                .and_then(|error| error.get("message"))
                .and_then(Json::as_str);
            if let Some(message) = message {
                let kind = value
                    .get("error")
                    .and_then(|error| error.get("type"))
                    .and_then(Json::as_str)
                    .unwrap_or("api_error");
                return laravel::Error::msg(format!("Stripe ({kind}): {message}"));
            }
        }
    }
    laravel::Error::from(error)
}
