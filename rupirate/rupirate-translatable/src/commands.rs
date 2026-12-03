use laravel::console::Console;
use laravel::container::Inject;

use crate::translatable::TranslatableService;

/// Show the configured default and fallback locales.
#[laravel::console::command("translatable:locales")]
pub async fn locales(
    console: &mut Console,
    service: Inject<TranslatableService>,
) -> laravel::Result<()> {
    console.line(&format!("Default locale: {}", service.default_locale()));
    console.line(&format!("Fallback locale: {}", service.fallback_locale()));
    Ok(())
}
