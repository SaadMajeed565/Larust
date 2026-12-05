//! Cashier: subscriptions and billing for Laravel Rust.
//!
//! A fluent wrapper over the Stripe HTTP API, in the shape of Laravel
//! Cashier: customers, subscriptions (create / swap / cancel / resume),
//! Checkout sessions, the billing portal, and invoices. Stripe webhooks are
//! verified with the endpoint secret and dispatched as framework events, so
//! an app listens with `#[listener(WebhookReceived)]`.
//!
//! The package talks to Stripe through the framework's HTTP client, so
//! `client::fake()` intercepts every call in tests. It keeps no local
//! subscription tables: Stripe is the source of truth, and the structs in
//! [`models`] are the Stripe objects themselves, with the status helpers
//! Cashier adds (`active`, `on_trial`, `on_grace_period`, ...).

pub mod cashier;
pub mod commands;
pub mod config;
pub mod http;
pub mod models;
pub mod provider;
pub mod stripe;
pub mod webhook;

pub use cashier::{Billable, Cashier};
pub use config::CashierConfig;
pub use models::{
    CheckoutSession, Customer, Invoice, PortalSession, Price, Subscription, SubscriptionItem,
    SubscriptionStatus,
};
pub use provider::CashierServiceProvider;
pub use stripe::{CheckoutMode, CheckoutOptions, ProrationBehavior, StripeClient};
pub use webhook::{verify_and_parse, verify_signature, WebhookEvent, WebhookReceived};
