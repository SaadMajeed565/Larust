# Changelog

## 0.1.0 — 2026-12-02

- `StripeClient`: form-encoded Stripe API calls (customers, subscriptions,
  Checkout sessions, billing-portal sessions, invoices) over the
  framework's HTTP client, pinned API version `2025-08-27.basil`;
  failures surface Stripe's own error message.
- `Cashier` service: `subscribe` / `subscribe_with_trial`, `cancel` /
  `resume`, `swap_price`, `set_quantity`, `checkout`, `billing_portal`,
  `invoices`, `create_customer_for` via the `Billable` trait.
- `Subscription` / `Customer` / `Invoice` / `CheckoutSession` /
  `PortalSession` models with Cashier's status helpers (`active`,
  `on_trial`, `on_grace_period`, `ended`, `past_due`, `incomplete`).
- Webhooks: `POST /stripe/webhook` verifies the `Stripe-Signature`
  header (HMAC-SHA256, timestamp tolerance, constant-time compare),
  parses into a typed `WebhookEvent`, and dispatches `WebhookReceived`
  for the app's listeners; bad signatures are `400`.
- `cashier:info` command.
