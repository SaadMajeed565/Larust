//! Entry point for the passport package.
//!
//! Install it in an application with:
//!
//! ```ignore
//! Application::configure().with_providers(|providers| {
//!     providers.add(rupirate_passport::PassportServiceProvider);
//! })
//! ```
//!
//! Then resolve [`Passport`](crate::passport::Passport) from the
//! container, run `migrate` once so the `oauth_*` tables exist, and
//! protect routes with
//! [`authenticate_with_passport`](crate::middleware::authenticate_with_passport).

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;

use crate::commands::{CreateClient, CreateToken};
use crate::config::PassportConfig;
use crate::passport::Passport;

pub struct PassportServiceProvider;

impl ServiceProvider for PassportServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Passport::new(
                app.config().section::<PassportConfig>().clone(),
            ))
        });

        app.migrations()
            .add(laravel::db::migrations!("database/migrations"));

        let config = app.config().section::<PassportConfig>().clone();
        if config.routes {
            let prefix = config.prefix.clone();
            app.routing().web(move |route| {
                route.get(&format!("{prefix}/authorize"), crate::http::authorize_get);
                route.post(&format!("{prefix}/authorize"), crate::http::authorize_post);
            });
            let prefix = config.prefix.clone();
            // The token endpoints take no middleware group: they are
            // machine-to-machine routes, with no session and no CSRF
            // check. (The `api` group would prefix them with `/api`.)
            app.routing().routes(move |route| {
                route.post(&format!("{prefix}/token"), crate::http::token);
                route.post(&format!("{prefix}/revoke"), crate::http::revoke);
                route.post(&format!("{prefix}/introspect"), crate::http::introspect);
            });
        }

        app.views()
            .namespace("passport", laravel::embed!("resources/views"));

        app.commands().add::<CreateClient>().add::<CreateToken>();

        // Discovers the `#[command]` functions in this crate.
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}
