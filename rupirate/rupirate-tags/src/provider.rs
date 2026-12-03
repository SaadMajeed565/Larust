use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::TagsConfig;
use crate::tags::TagService;

/// Entry point for the tags package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_tags::TagsServiceProvider);
/// })
/// ```
///
/// Then run `laravel migrate` to create the `tags` / `taggables`
/// tables, and resolve [`TagService`] wherever you need tagging.
pub struct TagsServiceProvider;

impl ServiceProvider for TagsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(TagService::new(
                &app.config().section::<TagsConfig>(),
            ))
        });

        app.migrations()
            .add(laravel::db::migrations!("database/migrations"));

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
