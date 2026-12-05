use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::Throttle;

use crate::config::SocialiteConfig;
use crate::drivers::Facebook;
use crate::socialite::Socialite;

/// Entry point for the socialite package.
///
/// Install it in an application with:
///
/// ```no_run
/// # use laravel::Application;
/// Application::configure().with_providers(|providers| {
///     providers.add(rupirate_socialite::SocialiteServiceProvider);
/// });
/// ```
///
/// Then set a provider's credentials (`{PROVIDER}_CLIENT_ID`,
/// `{PROVIDER}_CLIENT_SECRET`, `{PROVIDER}_REDIRECT_URI`) and send users
/// to `/auth/{provider}`. The package registers the Facebook driver on
/// top of the framework's Google, GitHub, and Microsoft drivers.
///
/// The login routes are throttled (60 requests a minute per client IP,
/// their own bucket): each visit creates a session entry, so a flood
/// would grow session storage. Over-limit requests get a 429.
pub struct SocialiteServiceProvider;

impl ServiceProvider for SocialiteServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.singleton(|app| async move {
            Ok(Socialite::new(
                app.config().section::<SocialiteConfig>().clone(),
            ))
        });

        app.social().extend("facebook", |_config| Facebook);

        if app.config().section::<SocialiteConfig>().routes {
            let prefix = app.config().section::<SocialiteConfig>().prefix.clone();
            app.routing().web(move |route| {
                route
                    .middleware(Throttle::per_minute(60).bucket("socialite-login"))
                    .group(|route| {
                        route.get(&format!("{prefix}/{{provider}}"), crate::http::redirect);
                        route.get(
                            &format!("{prefix}/{{provider}}/callback"),
                            crate::http::callback,
                        );
                    });
            });
        }
    }
}
