use laravel::config::Section;

/// Configuration for the cashier package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct CashierConfig {
    /// The Stripe secret key (`sk_test_...` / `sk_live_...`). Keep it out of
    /// source: set `STRIPE_SECRET` in the environment.
    #[env("STRIPE_SECRET", default = "")]
    pub secret_key: String,

    /// The Stripe webhook endpoint secret (`whsec_...`), for verifying the
    /// `Stripe-Signature` header on incoming webhooks.
    #[env("STRIPE_WEBHOOK_SECRET", default = "")]
    pub webhook_secret: String,

    /// The default currency for prices and invoices, as a three-letter code.
    #[env("CASHIER_CURRENCY", default = "usd")]
    pub currency: String,

    /// How old a webhook's timestamp may be, in seconds, before its
    /// signature is rejected (Stripe's own default is 300).
    #[env("CASHIER_WEBHOOK_TOLERANCE", default = 300)]
    pub webhook_tolerance: u64,
}
