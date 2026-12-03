use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::cashier::Cashier;
use crate::config::CashierConfig;

/// Entry point for the cashier package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_cashier::CashierServiceProvider);
/// })
/// ```
///
/// It registers the [`Cashier`] service (Stripe client + config), the
/// `POST /stripe/webhook` endpoint, and the `cashier:*` commands.
pub struct CashierServiceProvider;

impl ServiceProvider for CashierServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Cashier::from_config(
                app.config().section::<CashierConfig>(),
            ))
        });

        app.routing().routes(|route| {
            route.post("/stripe/webhook", crate::http::stripe_webhook);
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
