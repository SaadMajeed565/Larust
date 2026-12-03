# rupirate-socialite

OAuth login for Laravel Rust, in the Socialite style — the
[laravel/socialite](https://github.com/laravel/socialite) idea, in Rust.

Built on the framework's own social login (`laravel::auth::social`),
which already ships Google, GitHub, and Microsoft drivers with PKCE and
state checking. This package adds the Socialite-style API, a Facebook
driver, and ready-made routes.

## Install

```toml
[dependencies]
rupirate-socialite = { path = "../rupirate/rupirate-socialite" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


Register the provider in `src/app.rs`:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_socialite::SocialiteServiceProvider);
})
```

Set a provider's credentials in the environment:

```env
GOOGLE_CLIENT_ID=...
GOOGLE_CLIENT_SECRET=...
GOOGLE_REDIRECT_URI=https://example.com/auth/google/callback
```

A provider is configured only when both its client ID and secret are
set. The redirect URI defaults to `/auth/{provider}/callback` when
unset.

## Usage

Send users to `/auth/{provider}` — e.g. `/auth/google`. The callback at
`/auth/{provider}/callback` returns the profile as JSON by default:

```json
{"provider":"google","id":"1234","name":"Taylor","nickname":null,"email":"taylor@example.com","avatar":null}
```

For a real app, turn the package routes off (`SOCIALITE_ROUTES=false`)
and write your own handlers with the `Socialite` service:

```rust
use laravel::auth::social::Provider;
use laravel::container::Inject;
use laravel::http::Redirect;
use laravel::routing::Params;
use rupirate_socialite::Socialite;

pub async fn redirect(
    Params(provider): Params<Provider>,
    socialite: Inject<Socialite>,
) -> laravel::Result<Redirect> {
    socialite.redirect(provider)
}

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

Extra scopes or parameters, Socialite-style:

```rust
socialite
    .driver(Provider::GITHUB)
    .scopes(["repo"])
    .with([("allow_signup", "false")])
    .redirect()?;
```

The callback returns the full `social::User`, including the access
token — encrypt it before you store it (`Token` implements
`Encryptable`).

## Providers

| Provider | Driver | Scopes by default |
|---|---|---|
| `google` | framework built-in (OpenID Connect) | `openid`, `profile`, `email` |
| `github` | framework built-in (OAuth) | `read:user`, `user:email` |
| `microsoft` | framework built-in (OpenID Connect) | `openid`, `profile`, `email` |
| `facebook` | this package (Graph API) | `email`, `public_profile` |

More providers: implement `laravel::auth::social::Driver` and register
it with `app.social().extend("name", |_config| MyDriver)` in
`src/app.rs` — the framework's social login runs the rest of the flow
for every driver.

## Config

| Setting | Env | Default |
|---|---|---|
| `routes` | `SOCIALITE_ROUTES` | `true` |
| `prefix` | `SOCIALITE_PREFIX` | `/auth` |

## Testing

The framework's social fake replaces the providers in tests — no
credentials or network needed:

```rust
use laravel::auth::social::{self, Provider, User};

let social = social::fake()
    .with(Provider::GITHUB, User::fake("1234").name("Taylor").verified_email("taylor@example.com"))
    .denied(Provider::GOOGLE);

app.get("/auth/github").await.assert_redirect_to("https://social.fake/github/authorize");
social.assert_redirected(Provider::GITHUB);
```
