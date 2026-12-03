# rupirate-suspicious-login

Detect logins from new devices or locations for Laravel Rust — Spatie
`spatie/laravel-suspicious-login` style.

## Install

```toml
[dependencies]
rupirate-suspicious-login = { path = "../rupirate/rupirate-suspicious-login" }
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
    providers.add(rupirate_suspicious_login::SuspiciousLoginServiceProvider);
})
```

## Usage

There is no framework login event in Laravel Rust 0.1.4, so call the
service from your login handler after a successful login:

```rust
use laravel::container::Inject;
use rupirate_suspicious_login::{LoginContext, SuspiciousLogin};

async fn after_login(
    login: Inject<SuspiciousLogin>,
    request: laravel::http::Request,
) {
    let verdict = login.check_and_record("user-42", &LoginContext::from_request(&request));
    if verdict.is_suspicious() {
        // e.g. ask for email verification, or just log it
        tracing::warn!(reason = verdict.reason(), "suspicious login");
    }
}
```

- The user's first login is the baseline, not suspicious.
- A login is suspicious when its device (browser + OS, from the
  user-agent) or its network (the /24 for IPv4, /64 prefix for IPv6 —
  a location proxy, no GeoIP database) has never been seen for that
  user. Same /24 with a different last octet is still known.
- On a suspicious login the service dispatches a
  `SuspiciousLoginDetected` event (when notifications are enabled) —
  listen for it to mail the user:

```rust
use laravel::event::Event;
use rupirate_suspicious_login::SuspiciousLoginDetected;

events.listen(|event: Event<SuspiciousLoginDetected>| async move {
    tracing::warn!(user = %event.user_id, reason = %event.reason, "suspicious login");
});
```

Bring your own storage by implementing `LoginStore` and building the
service with `SuspiciousLogin::with_store(...)` (database, Redis, …).

## Commands

```bash
laravel suspicious-login:list user-42     # known devices + networks
laravel suspicious-login:forget user-42   # next login becomes the baseline
```

## Config

| Setting | Env | Default |
|---|---|---|
| `notify_on_suspicious` | `SUSPICIOUS_LOGIN_NOTIFY` | `true` |
| `max_known_per_user` | `SUSPICIOUS_LOGIN_MAX_KNOWN` | `10` |
