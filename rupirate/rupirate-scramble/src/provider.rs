use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::config::ScrambleConfig;
use crate::Scramble;

/// Entry point for the scramble package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_scramble::ScrambleServiceProvider);
/// })
/// ```
///
/// The provider registers the [`Scramble`] service and the
/// `scramble:export` command. It deliberately registers no HTTP routes:
/// Laravel Rust 0.1.4 exposes the route table on `Application` (as
/// `route:list` uses it) but not to request handlers, so a live
/// `GET /docs/api.json` endpoint cannot read the routes yet. Export the
/// document with `scramble:export` and serve the file (or the `--ui` docs
/// page) as a static asset instead.
pub struct ScrambleServiceProvider;

impl ServiceProvider for ScrambleServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Scramble::new(
                app.config().section::<ScrambleConfig>().clone(),
            ))
        });

        app.commands().add::<crate::commands::Export>();
    }
}
