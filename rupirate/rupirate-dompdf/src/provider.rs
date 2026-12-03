use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::Dompdf;
use crate::config::DompdfConfig;

/// Entry point for the dompdf package.
///
/// Install it in an application with:
///
/// ```ignore
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_dompdf::DompdfServiceProvider);
/// })
/// ```
///
/// The provider registers the `Dompdf` singleton. Rendering needs the
/// `minijinja` feature (enabled by this crate) for `load_view`.
pub struct DompdfServiceProvider;

impl ServiceProvider for DompdfServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Dompdf::new(app.config().section::<DompdfConfig>().clone()))
        });
    }
}
