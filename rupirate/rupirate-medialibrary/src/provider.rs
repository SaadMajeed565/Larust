use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::MediaLibraryConfig;
use crate::library::MediaLibrary;

/// Entry point for the media library package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_medialibrary::MediaLibraryServiceProvider);
/// })
/// ```
pub struct MediaLibraryServiceProvider;

impl ServiceProvider for MediaLibraryServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(MediaLibrary::new(
                app.config().section::<MediaLibraryConfig>(),
            ))
        });

        app.migrations()
            .add(laravel::db::migrations!("database/migrations"));

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
