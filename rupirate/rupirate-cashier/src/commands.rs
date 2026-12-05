use laravel::cache;
use laravel::config::Section;
use laravel::console::Console;
use laravel::container::Inject;

use crate::cashier::Cashier;
use crate::config::CashierConfig;

/// Report how Cashier is configured. Secrets are never printed, only
/// whether they are set.
#[laravel::console::command("cashier:info")]
pub async fn info(
    console: &mut Console,
    cashier: Inject<Cashier>,
    config: Section<CashierConfig>,
) -> laravel::Result<()> {
    console.line(format!("Currency: {}", cashier.currency()));
    console.line(format!("Stripe key set: {}", cashier.configured()));
    console.line(format!(
        "Webhook secret set: {}",
        !config.webhook_secret.is_empty()
    ));
    console.line(format!("Webhook tolerance: {}s", config.webhook_tolerance));
    console.line(format!(
        "Webhook dedup store: {}",
        cache::manager().default_store_name()
    ));
    console.line("Webhook endpoint: POST /stripe/webhook");
    Ok(())
}
