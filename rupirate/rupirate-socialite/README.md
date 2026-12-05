# rupirate-socialite

OAuth login for Laravel Rust, in the Socialite style: send users to a provider to log in, and get their verified profile back.

Inspired by [laravel/socialite](https://github.com/laravel/socialite), rebuilt natively in Rust on the framework's own social login. Google, GitHub, and Microsoft come from the framework, and this package adds the Socialite-style API, a Facebook driver, and ready-made routes. This package is not affiliated with Laravel.

## Features

- Redirect and callback routes for every provider, under `/auth` by default.
- Google, GitHub, and Microsoft drivers from the framework, plus a Facebook driver on Graph API v26.0.
- The verified profile as JSON, with the access token left out of the response.
- A per-login nonce, checked in constant time, on top of the framework state and S256 PKCE.
- Extra scopes and authorization parameters on any login.
- Login routes throttled at 60 requests a minute per client IP.
- Audit logging of logins, denials, and failed callbacks, never of secrets.

## Installation

```toml
[dependencies]
rupirate-socialite = "0.2.2"
```

Or from a local checkout of <https://github.com/SaadMajeed565/rupirate>:

```toml
[dependencies]
rupirate-socialite = { path = "../rupirate-socialite" }
```

Register the provider in `src/app.rs`:

```rust
use laravel::Application;
use rupirate_socialite::SocialiteServiceProvider;

Application::configure().with_providers(|providers| {
    providers.add(SocialiteServiceProvider);
});
```

Set a provider's credentials in the environment:

```env
GOOGLE_CLIENT_ID=...
GOOGLE_CLIENT_SECRET=...
GOOGLE_REDIRECT_URI=https://example.com/auth/google/callback
```

A provider is configured only when both its client ID and secret are set. The package ships no migrations, so there is nothing to migrate.

## Quick Start

The package routes already handle the login: send Taylor to `/auth/google`, and the callback at `/auth/google/callback` returns her profile as JSON. To log her in, set `SOCIALITE_ROUTES=false` and write your own callback:

```rust
use laravel::auth::social::Provider;
use laravel::container::Inject;
use laravel::http::Redirect;
use laravel::routing::Params;
use rupirate_socialite::Socialite;

pub async fn callback(
    Params(provider): Params<Provider>,
    socialite: Inject<Socialite>,
) -> laravel::Result<Redirect> {
    let profile = socialite.user(provider).await?;
    // Find or create the user by `profile.provider` + `profile.id`,
    // then log them in.
    Ok(Redirect::to("/dashboard"))
}
```

Link by provider plus id, not by email. The id never changes, and the email is only filled when the provider verified it.

## Configuration

| Env var | Default | Description |
|---|---|---|
| `SOCIALITE_ROUTES` | `true` | Register the package redirect and callback routes |
| `SOCIALITE_PREFIX` | `/auth` | URL prefix of the package routes |
| `{PROVIDER}_CLIENT_ID` | _(unset)_ | The provider client ID, such as `GOOGLE_CLIENT_ID` |
| `{PROVIDER}_CLIENT_SECRET` | _(unset)_ | The provider client secret |
| `{PROVIDER}_REDIRECT_URI` | `/auth/{provider}/callback` | The callback URL registered with the provider |

## Documentation

See [DOCUMENTATION.md](DOCUMENTATION.md) for the full guide.

## Limitations

- No Apple Sign In. It is planned for 0.3.0: its client secret is a signed ES256 JWT, not a static secret, and its callback is a form POST.
- The framework does not check the ID token `exp`, `iat`, or `nonce` claims. It checks the audience, and Google and Microsoft check the issuer.
- No live provider round-trip has been tested. The tests run against the framework fakes and dummy credentials, and the crate has never run in a real app.

## License

MIT. See [LICENSE](LICENSE).
