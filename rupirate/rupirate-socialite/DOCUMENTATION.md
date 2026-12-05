# rupirate-socialite

- [Introduction](#introduction)
- [Installation](#installation)
- [Getting Started](#getting-started)
- [Redirect and callback](#redirect-and-callback)
  - [The redirect](#the-redirect)
  - [The callback](#the-callback)
- [The profile](#the-profile)
  - [Email verification](#email-verification)
- [Providers](#providers)
  - [Facebook](#facebook)
- [Extra scopes and parameters](#extra-scopes-and-parameters)
- [Storing the token](#storing-the-token)
- [Custom drivers](#custom-drivers)
- [Security](#security)
  - [The login nonce](#the-login-nonce)
  - [Throttling](#throttling)
  - [Audit logging](#audit-logging)
  - [Provider errors](#provider-errors)
- [Testing](#testing)
- [Configuration](#configuration)
- [Limitations](#limitations)
- [License](#license)

## Introduction

`rupirate-socialite` lets users log in with a provider account instead of a password. You send the user to the provider, the provider checks them, and your app gets their verified profile back.

The package has five core ideas:

- A **provider** is where the user logs in: Google, GitHub, Microsoft, or Facebook. Your app never sees the password.
- A **login** has two halves: the redirect sends the user to the provider, and the callback receives them back.
- A **profile** is what comes back: the provider, the user id at that provider, and their name, nickname, email, and avatar when the provider has them.
- The **`Socialite` service** runs the flow. It has three calls: `redirect`, `user`, and `driver`.
- The **package routes** are a demo, not a login. They return the profile as JSON and never log anyone in.

This guide uses one example throughout: a web app where Taylor clicks "Sign in with Google". She is sent to Google, logs in there, and comes back to the app, which gets her profile and gives her an account. Swap in your own provider and user. The flow stays the same.

## Installation

Add the crate to your `Cargo.toml`:

```toml
[dependencies]
rupirate-socialite = "0.2.2"
```

Or from a local checkout of <https://github.com/SaadMajeed565/rupirate>:

```toml
[dependencies]
rupirate-socialite = { path = "../rupirate-socialite" }
```

Register the provider in your application. The provider lives in `src/provider.rs`:

```rust
use laravel::Application;
use rupirate_socialite::SocialiteServiceProvider;

Application::configure().with_providers(|providers| {
    providers.add(SocialiteServiceProvider);
});
```

The provider registers the `Socialite` service as a singleton, registers the Facebook driver, and registers the package routes. The package ships no migrations, so there is nothing to migrate.

## Getting Started

Set Google's credentials in the environment:

```env
GOOGLE_CLIENT_ID=...
GOOGLE_CLIENT_SECRET=...
GOOGLE_REDIRECT_URI=https://example.com/auth/google/callback
```

Both the client ID and the secret must be set, or Google is not configured. The redirect URI defaults to `/auth/google/callback` when unset.

Taylor clicks "Sign in with Google". Your app sends her to `/auth/google`, Google asks her to log in, and Google sends her back to `/auth/google/callback`. The package callback returns her profile as JSON:

```json
{"provider":"google","id":"1234","name":"Taylor","nickname":null,"email":"taylor@example.com","avatar":null}
```

That is all the package routes do. They never log anyone in, and the access token is left out of the JSON on purpose. The real login happens in your own callback, which you write with the `Socialite` service. The service lives in `src/socialite.rs`:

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

Turn the package routes off first, with `SOCIALITE_ROUTES=false`, so your routes own the URLs. Link by provider plus id, not by email. The id never changes for that user at that provider.

## Redirect and callback

The two handlers live in `src/http.rs`. They run on the `web` group, so the login has a session. A login outside the `web` group fails: the state and the PKCE verifier live in the session.

| Route | What it does |
|---|---|
| `GET {prefix}/{provider}` | Sends the user to the provider to log in. |
| `GET {prefix}/{provider}/callback` | Receives the user back and returns the profile as JSON. |

The `{prefix}` is `/auth` by default. Change it with `SOCIALITE_PREFIX`, together with the providers' `{PROVIDER}_REDIRECT_URI` values.

### The redirect

Send Taylor to Google with `Socialite::redirect`:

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
```

This is the handler the package route already runs for you. You only need to write it yourself when you turn the package routes off.

The redirect stores a 40-character random state and a 64-character PKCE verifier in the session, under `social.{provider}`, and sends Taylor to Google with the state and the S256 challenge. The state is compared in constant time on the callback and consumed single-use, so a replayed callback fails. A second login with the same provider overwrites the first: only one login per provider can be pending in a session at a time.

A login with an unknown provider, or one whose credentials are not set, fails with a 404. The 404 says only "Not Found", so visitors do not find out how the app is configured. A warning in the log names the variables to set.

> [!NOTE]
> An Inertia visit to the redirect gets a 409 with an `X-Inertia-Location` header instead of a redirect, so the browser goes to the provider with a full page load.

### The callback

Google sends Taylor back to `/auth/google/callback` with a code and the state. The package callback checks the login nonce, exchanges the code, and returns her profile as JSON. The nonce check runs before the profile is fetched.

Write your own callback when you want a real login. It calls `socialite.user(provider)`, which returns the full profile including the access token. Here `socialite` is the injected `Socialite` service, as in the Getting Started callback:

```rust
let profile = socialite.user(provider).await?;
```

Each login's callback works once. A callback that does not match a login this session started fails, and the state is already consumed, so a retry starts a new login from the redirect.

| Failure | Response |
|---|---|
| Taylor cancels the login at the provider | 403 |
| The callback state does not match the session, the login already finished, or the provider sent no code | 403 |
| The provider is unknown or not configured | 404 |
| The provider reports an error, or its response cannot be trusted | 502 |
| The profile has no id | 502 |

## The profile

The profile is the `social::User` the framework returns. `ProfileResponse` is the JSON shape the package callback returns, and it lives in `src/socialite.rs`. It leaves the token out: the callback answers the browser, and the token belongs in server-side code.

| Field | Type | What it is |
|---|---|---|
| `provider` | `Provider` | The provider Taylor logged in with, such as `google`. |
| `id` | `String` | Her id at the provider. It never changes, so it is the key you link your account to. |
| `name` | `Option<String>` | Her full name, when the provider has it. |
| `nickname` | `Option<String>` | Her handle, such as a GitHub login. |
| `email` | `Option<Email>` | Her email address, with whether the provider verified it. |
| `avatar` | `Option<String>` | The URL of her avatar. |
| `token` | `Token` | The access token, refresh token, expiry, and granted scopes. |
| `raw` | `serde_json::Value` | The profile exactly as the provider sent it. |

The JSON callback turns the profile into `ProfileResponse`, so `email` there is a plain string or `null`, and `token` and `raw` are absent. Use `verified_email()` to read the email: it returns the address only when the provider verified it.

```rust
let email = profile.verified_email();
// Some("taylor@example.com") for Taylor's Google login.
```

### Email verification

The profile email is only filled when the provider verified the address. `verified_email()` is the account-linking key. Google and Microsoft attest through their ID tokens, and GitHub attests through its `/user/emails` endpoint, which returns the primary address with its verified flag.

Facebook does not attest in its `/me` response: there is no `email_verified` field. The Facebook driver marks the email unverified, so the profile email comes back empty for a Facebook login. A Facebook login never links an account by email on its own. Ask the user to confirm the address another way, or link by the Facebook id instead.

## Providers

The drivers live in `src/drivers.rs`. The framework ships Google, GitHub, and Microsoft, and this package adds Facebook.

| Provider | Driver | Scopes by default |
|---|---|---|
| `google` | framework built-in (OpenID Connect) | `openid`, `email`, `profile` |
| `github` | framework built-in (OAuth) | `read:user`, `user:email` |
| `microsoft` | framework built-in (OpenID Connect) | `openid`, `email`, `profile` |
| `facebook` | this package (Graph API v26.0) | `email`, `public_profile` |

`Socialite::drivers()` returns the four names:

```rust
assert_eq!(
    Socialite::drivers(),
    ["google", "github", "microsoft", "facebook"]
);
```

A driver an app registers itself works in the flow but is not listed there. The framework keeps its driver registry private, so the list cannot read it. List custom drivers in the app's own code.

### Facebook

The Facebook driver lives in `src/drivers/facebook.rs`. It pins Graph API v26.0 in one public constant, and all three URLs are built from it:

```rust
use rupirate_socialite::drivers::facebook::GRAPH_API_VERSION;

assert_eq!(GRAPH_API_VERSION, "v26.0");
```

Meta retires old versions on a public clock: v19.0 was removed in May 2026. The next sunset should break a test, not a login, because the test suite asserts the constant.

The driver reads `/me` directly, with the fields `id,name,email,picture.type(large)`. `/me` is not an OpenID Connect userinfo endpoint, so it is read directly instead of through `Tokens::user_info`. It uses the framework's no-redirect provider client (`Client::for_provider()`), so credentials only reach Facebook. The avatar comes from `picture.data.url`, and the nickname is always `None`.

## Extra scopes and parameters

The defaults are enough for a login. When you need more, use `driver()` instead of `redirect()`:

```rust
socialite
    .driver(Provider::GITHUB)
    .scopes(["repo"])
    .with([("allow_signup", "false")])
    .redirect()?;
```

`scopes` adds scopes on top of the provider defaults, and a scope already in the defaults is not repeated. `with` adds extra authorization parameters, such as `prompt` or `login_hint`. The login then runs exactly as before.

> [!WARNING]
> `with` panics when you pass a parameter social login sets itself: `client_id`, `redirect_uri`, `response_type`, `scope`, `state`, `code_challenge`, or `code_challenge_method`.

## Storing the token

The callback in your own handler returns the full profile, including the token. If you keep the token, encrypt it before you store it. `Token` derives `Serialize`, so the framework encryption works on it directly:

```rust
use laravel::auth::social::Token;

let encrypted = laravel::crypt::encrypt(&profile.token)?;
let token: Token = laravel::crypt::decrypt(&encrypted)?;
```

Never put a token in a response body, a log line, or a URL. Debug output redacts the access and refresh tokens, but serialized output does not: serializing a `User` writes the tokens in plain text.

> [!NOTE]
> `Token` also implements `Encryptable` for model attribute encryption, but only when the framework `database` feature is on. Without that feature, use `laravel::crypt::encrypt` as above.

## Custom drivers

Implement `laravel::auth::social::Driver` and register it with `app.social().extend`. The framework's social login runs the rest of the flow for every driver. The Facebook registration in `src/provider.rs` shows the shape:

```rust
app.social().extend("facebook", |_config| Facebook);
```

A driver has four methods. All four are required:

| Method | What it does |
|---|---|
| `authorize_url()` | The URL where the provider asks the user to approve the app. |
| `token_url()` | The URL where the code is exchanged for tokens. |
| `scopes()` | The scopes every login asks for. |
| `user(tokens)` | Reads the profile, from the ID token or the provider API. |

For an OpenID Connect provider, `user` reads the claims with `tokens.id_token()` or the profile with `tokens.user_info(url)`. The framework sends the client ID and secret in the token exchange, and checks the callback state and the PKCE verifier, for every driver. A later registration under the same name replaces an earlier one, including a built-in provider.

```rust
use laravel::auth::social::{self, Driver, Profile, Tokens};

struct GitLab;

impl Driver for GitLab {
    fn authorize_url(&self) -> String {
        "https://gitlab.com/oauth/authorize".to_owned()
    }

    fn token_url(&self) -> String {
        "https://gitlab.com/oauth/token".to_owned()
    }

    fn scopes(&self) -> &[&str] {
        &["openid", "profile", "email"]
    }

    async fn user(&self, tokens: &Tokens<'_>) -> Result<Profile, social::Error> {
        tokens.user_info("https://gitlab.com/oauth/userinfo").await
    }
}
```

Register it in `src/app.rs`, inside `with_services`, and set its credentials as `{PROVIDER}_CLIENT_ID`, `{PROVIDER}_CLIENT_SECRET`, and `{PROVIDER}_REDIRECT_URI`:

```rust
Application::configure().with_services(|app| {
    app.social().extend("gitlab", |_config| GitLab);
});
```

## Security

The login is bound to the browser that started it twice: the framework state, kept in the session and checked single-use, and a per-login nonce, kept in the session and carried in a cookie. The state alone stops the straightforward login-CSRF attack. The nonce adds a second, browser-bound check, so the protection does not rest entirely on the session store.

### The login nonce

The nonce lives in `src/http.rs`. The redirect stores a 40-character random nonce in the session, under `socialite.{provider}.nonce`, and sets it as the `socialite_nonce_{provider}` cookie. The callback checks it in constant time before the profile is fetched.

A callback whose nonce is missing or does not match is a 403, and the state is left unconsumed, so the same browser can retry. A matching nonce is forgotten from the session, and the cookie is removed on a completed login. The cookie is encrypted at rest by the `web` group's `EncryptCookies`.

The check is skipped when the session holds no nonce. That covers a login started before this check existed, and tests running against the social fake, whose requests do not share a session. In those cases the framework state check is the only gate.

### Throttling

The login routes are throttled at 60 requests a minute per client IP, in their own bucket, `socialite-login`. The 61st login in a minute gets a 429. The throttle lives in `src/provider.rs`.

### Audit logging

Logins, denials, invalid-state callbacks, and provider errors are logged through the `log` facade. The log carries the provider, the outcome, and the user id on a completed login. It never carries the code, the state, or a token.

| Event | What is logged |
|---|---|
| Login started | The provider. |
| Login completed | The provider and the user id. |
| Login denied by the user | The provider. |
| Callback rejected, bad nonce or bad state | The provider and the reason. |
| Provider error on the callback | The provider. |

### Provider errors

A provider error becomes a generic 502: "the provider returned an error". The provider `error_description` is logged, never reflected, because it can echo request parameters. A forged callback with no login is a 403, and a callback for the wrong provider is a 403: the state lives under the provider that started the login.

## Testing

The framework social fake replaces the providers in tests, so no credentials or network are needed. The crate tests live in `tests/package.rs`, and the attack tests in `tests/redteam.rs`:

```rust
use laravel::auth::social::{self, Provider, User};

let social = social::fake()
    .with(Provider::GITHUB, User::fake("1234").name("Taylor").verified_email("taylor@example.com"))
    .denied(Provider::GOOGLE);

app.get("/auth/github").await.assert_redirect_to("https://social.fake/github/authorize");
social.assert_redirected(Provider::GITHUB);
```

The fake stays active while you hold the handle. Dropping it restores real logins, so bind it to a name. The fake replaces only registered providers: a name no provider is registered under still gets a 404.

The crate tests also cover the real flow, with dummy credentials and the framework HTTP fake standing in for the provider token and user-info endpoints. State, PKCE, the token exchange, and the nonce are exercised, not only the social fake. The red-team suite covers forged callbacks, state reuse, wrong-provider callbacks, missing and wrong nonces, provider-error reflection, and the throttle.

## Configuration

The config struct lives in `src/config.rs`. Every setting is an env var. Provider credentials live in the framework `social` section, not here.

| Env var | Default | Description |
|---|---|---|
| `SOCIALITE_ROUTES` | `true` | Register the package redirect and callback routes. Turn off when the app defines its own handlers. |
| `SOCIALITE_PREFIX` | `/auth` | URL prefix of the package routes. Change it only together with the providers' `{PROVIDER}_REDIRECT_URI` values. |
| `{PROVIDER}_CLIENT_ID` | _(unset)_ | The provider client ID, such as `GOOGLE_CLIENT_ID`. |
| `{PROVIDER}_CLIENT_SECRET` | _(unset)_ | The provider client secret. |
| `{PROVIDER}_REDIRECT_URI` | `/auth/{provider}/callback` | The callback URL registered with the provider. |

A provider is configured only when both its client ID and secret are set. You can also read the config in code:

```rust
let socialite = app.resolve::<Socialite>().await;
assert!(socialite.routes_enabled());
assert_eq!(socialite.prefix(), "/auth");
```

## Limitations

- No Apple Sign In. Apple is not included in this version. It is a planned 0.3.0 feature: its client secret is a signed ES256 JWT, not a static secret, and its callback is a form POST, so it needs a POST route and possibly framework changes.
- ID token `exp`, `iat`, and `nonce` are unchecked. The framework checks the ID token audience (`aud`) and, for Google and Microsoft, the issuer (`iss`), but it does not check the token expiry, its issued-at time, or the login nonce. That gap lives in the framework, not in this crate, and closing it needs a framework change.
- No stateless login. The flow needs a session: the state and the PKCE verifier live there, and the framework login errors without one. Mobile and API clients cannot log in through these routes without a session. A stateless mode needs a framework change, not a crate fix.
- One pending login per provider per session. Starting a second login with the same provider overwrites the first.
- No live provider round-trip has been tested. The tests run against the framework fakes, dummy credentials, and the HTTP fake. The crate has never run in a real app.

## License

MIT. See [LICENSE](LICENSE).
