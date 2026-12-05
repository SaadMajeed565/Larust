# rupirate-socialite

OAuth login for Laravel Rust, in the Socialite style: the
[laravel/socialite](https://github.com/laravel/socialite) idea, in Rust.

Built on the framework's own social login (`laravel::auth::social`),
which already ships Google, GitHub, and Microsoft drivers with PKCE and
state checking. This package adds the Socialite-style API, a Facebook
driver, and ready-made routes.

## Install

From crates.io:

```toml
[dependencies]
rupirate-socialite = "0.2.0"
```

Or from a local checkout of <https://github.com/SaadMajeed565/rupirate>:

```toml
[dependencies]
rupirate-socialite = { path = "../rupirate-socialite" }
```

(the path is relative to your app's `Cargo.toml`).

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

Send users to `/auth/{provider}`, e.g. `/auth/google`. The callback at
`/auth/{provider}/callback` returns the profile as JSON by default:

```json
{"provider":"google","id":"1234","name":"Taylor","nickname":null,"email":"taylor@example.com","avatar":null}
```

The default callback is a demo, not a login: it returns the profile
and never logs the user in. For a real app, turn the package routes
off (`SOCIALITE_ROUTES=false`) and write your own handlers with the
`Socialite` service:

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
token, encrypt it before you store it (`Token` implements
`Encryptable`).

## Providers

| Provider | Driver | Scopes by default |
|---|---|---|
| `google` | framework built-in (OpenID Connect) | `openid`, `profile`, `email` |
| `github` | framework built-in (OAuth) | `read:user`, `user:email` |
| `microsoft` | framework built-in (OpenID Connect) | `openid`, `profile`, `email` |
| `facebook` | this package (Graph API v26.0) | `email`, `public_profile` |

The Facebook driver pins Graph API v26.0 in one constant
(`GRAPH_API_VERSION` in `src/drivers/facebook.rs`), and the test suite
asserts it, Meta retires old versions on a public clock (v19.0 was
removed in May 2026), so the next sunset should break a test, not a
login. The driver reads `/me` directly (it is not an OpenID Connect
userinfo endpoint) through the framework's no-redirect provider
client, so credentials only reach Facebook.

More providers: implement `laravel::auth::social::Driver` and register
it with `app.social().extend("name", |_config| MyDriver)` in
`src/app.rs`, the framework's social login runs the rest of the flow
for every driver. Note that `Socialite::drivers()` lists only the
built-in providers plus the ones this package registers; a driver an
app registers itself works in the flow but is not listed there, because
the framework keeps its driver registry private.

## Email verification

The profile's `email` is only filled when the provider verified the
address, `verified_email()` is the account-linking key, and it returns
an address only when the provider attested it. Google and Microsoft
attest through their ID tokens; GitHub attests through its API. **Facebook
does not attest in its `/me` response** (there is no `email_verified`
field), so a Facebook email is marked unverified and the profile's
`email` comes back empty, a Facebook login never links an account by
email on its own. Your app should ask the user to confirm the address
another way, or link by the Facebook id instead.

## Config

| Setting | Env | Default |
|---|---|---|
| `routes` | `SOCIALITE_ROUTES` | `true` |
| `prefix` | `SOCIALITE_PREFIX` | `/auth` |

## Security

The login is bound to the browser that started it twice: the
framework's state (kept in the session, checked single-use, with S256
PKCE) and a per-login nonce (kept in the session, carried in a cookie,
checked in constant time before the profile is fetched). A callback
whose nonce is missing or does not match is a 403, and the state is
left unconsumed, so the same browser can retry. Only one login per
provider can be pending in a session at a time: starting a second one
overwrites the first.

The login routes are throttled at 60 requests a minute per client IP
(their own bucket), so a flood costs one cache counter per request
instead of a session entry each. Over-limit requests get a 429.

Logins, denials, invalid-state callbacks, and provider errors are
logged through the `log` facade (provider, outcome, and user id,
never the code, the state, or a token). A provider error becomes a
generic 502; the provider's `error_description` is logged, never
reflected, because it can echo request parameters.

## Limitations

- **No stateless login.** The flow needs a session: the state and the
  PKCE verifier live there, and the framework's login errors without
  one. Mobile and API clients cannot log in through these routes
  without a session. A stateless mode (signed state in a cookie, no
  session) needs a framework change, not a crate fix, the framework
  stores the pending login in the session and has no other place for
  it.
- **One pending login per provider per session.** See Security above.

## Testing

The framework's social fake replaces the providers in tests, no
credentials or network needed:

```rust
use laravel::auth::social::{self, Provider, User};

let social = social::fake()
    .with(Provider::GITHUB, User::fake("1234").name("Taylor").verified_email("taylor@example.com"))
    .denied(Provider::GOOGLE);

app.get("/auth/github").await.assert_redirect_to("https://social.fake/github/authorize");
social.assert_redirected(Provider::GITHUB);
```

The crate's own tests also cover the real flow (dummy credentials plus
the framework's HTTP fake standing in for the provider's token and
user-info endpoints), so state, PKCE, the token exchange, and the
nonce are exercised, not only the social fake. The red-team suite
covers forged callbacks, state reuse, wrong-provider callbacks,
missing and wrong nonces, provider-error reflection, and the throttle.
