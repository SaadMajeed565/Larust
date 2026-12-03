use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::MarkdownConfig;
use crate::markdown::Markdown;

/// Entry point for the Markdown package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_markdown::MarkdownServiceProvider);
/// })
/// ```
///
/// Then inject `Markdown` wherever it is needed.
pub struct MarkdownServiceProvider;

impl ServiceProvider for MarkdownServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            let config = app.config().section::<MarkdownConfig>();
            Ok(Markdown::from_config(&config))
        });

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
