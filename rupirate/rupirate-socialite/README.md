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

## The example in this guide

We use one example through this whole guide: a web app where a user,
Taylor, clicks "Sign in with Google". She is sent to Google, logs in
there, and comes back to the app, which gets her profile and gives
her an account. Swap in your own provider and user; the flow stays
the same.

## Concepts

Five ideas carry the whole package. Learn them here and the rest of
this guide is just the details.

### A provider is where the user logs in

A provider is Google, GitHub, Microsoft, or Facebook: the service
that checks the user's password and vouches for who they are. Your
app never sees the password. It only asks the provider, "who is
this?" and trusts the answer. Each provider needs its own client ID
and secret in the environment (see Install above). A provider with
no credentials is not configured, and a login with it fails with a
404.

### The login has two halves: redirect and callback

The redirect sends the user away to the provider. The callback
receives them back. The redirect is `GET /auth/{provider}`, for
example `GET /auth/google`. The callback is
`GET /auth/{provider}/callback`. Between the two, the provider does
the login. Your app's job is only to start the trip and to handle
the return.

### The profile is what comes back

The callback gives you a profile: the provider, the user's id at
that provider, and their name, nickname, email, and avatar when the
provider has them. The id never changes for that user at that
provider, so it is the key you link your own account to. The
profile also carries the access token, for calling the provider's
API as the user, but the token is not part of the profile JSON the
package routes return (see Step 3 below).

### The `Socialite` service runs the flow

`Socialite` is the service you resolve from the container. It has
three calls. `redirect(provider)` sends the user to the provider.
`user(provider)` fetches the profile on the callback. And
`driver(provider)` starts a login with extra scopes or parameters
(see Step 5 below). Everything else in this package, the routes,
the Facebook driver, the nonce, is built around these three calls.

### The package routes are a demo, your handlers are the login

Out of the box the package registers the redirect and callback
routes for you, and the callback returns the profile as JSON. That
is a demo, not a login: it never logs anyone in. For a real app,
turn the package routes off (`SOCIALITE_ROUTES=false`) and write
your own handlers with the `Socialite` service (see Step 4 below).
Your callback finds or creates the user by provider plus id, then
logs them in.

## The walkthrough

This is the whole flow, in six steps, with the Google example.

### Step 1: set Google's credentials

```env
GOOGLE_CLIENT_ID=...
GOOGLE_CLIENT_SECRET=...
GOOGLE_REDIRECT_URI=https://example.com/auth/google/callback
```

Both the client ID and the secret must be set, or Google is not
configured. The redirect URI defaults to
`/auth/google/callback` when unset.

### Step 2: send Taylor to Google

Taylor clicks "Sign in with Google". Your app sends her to
`/auth/google`. The package route there runs `Socialite::redirect`,
which sends her to Google with a random state and a PKCE challenge
kept in the session, plus a per-login nonce kept in the session and
in a cookie (see Security below). Google asks Taylor to log in.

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

This is the handler the package route already runs for you. You
only need to write it yourself when you turn the package routes
off (Step 4).

### Step 3: Google sends Taylor back, and the callback returns her profile

Google sends Taylor back to `/auth/google/callback`. The package
callback checks the nonce, exchanges the code, and returns her
profile as JSON:

```json
{"provider":"google","id":"1234","name":"Taylor","nickname":null,"email":"taylor@example.com","avatar":null}
```

That is the demo behaviour, and it is all the package routes do:
they return the profile and never log the user in. The access
token is left out of this JSON on purpose: the callback answers
the browser, and the token belongs in server-side code, not in a
response body. The next step is where the real login happens.

### Step 4: write your own callback and log Taylor in

Turn the package routes off:

```env
SOCIALITE_ROUTES=false
```

Then write your own handlers. The callback calls
`socialite.user(provider)`, which returns the full `social::User`,
and your code finds or creates the user by `profile.provider` plus
`profile.id`, then logs them in:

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

Link by provider plus id, not by email. The id never changes, and
the email is only filled when the provider verified it (see Email
verification below). A login whose callback does not match one
this session started fails, and each login's callback works once.

### Step 5: ask for more scopes or parameters

The defaults are enough for a login. When you need more, use
`driver()` instead of `redirect()`, Socialite-style:

```rust
socialite
    .driver(Provider::GITHUB)
    .scopes(["repo"])
    .with([("allow_signup", "false")])
    .redirect()?;
```

`scopes` adds scopes on top of the provider's defaults (see the
Providers table below). `with` adds extra authorization
parameters. The login then runs exactly as in Steps 2 to 4.

### Step 6: store the token, encrypted

The callback in Step 4 returns the full `social::User`, including
the access token. If you keep the token, encrypt it before you
store it: `Token` implements `Encryptable`. Never put it in a
response body, a log line, or a URL.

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
- **No Apple Sign In.** Apple is not included in this version. It is
  a planned 0.3.0 feature: its client secret is a signed ES256 JWT,
  not a static secret, and its callback is a form POST, so it needs
  a POST route and possibly framework changes.
- **ID token `exp`, `iat`, and `nonce` are unchecked.** The
  framework checks the ID token's audience (`aud`) and, for Google
  and Microsoft, the issuer (`iss`), but it does not check the
  token's expiry, its issued-at time, or the login nonce. That gap
  lives in the framework, not in this crate, and closing it needs a
  framework change.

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
