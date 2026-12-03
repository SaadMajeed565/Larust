# rupirate-honeypot

Spam protection for forms, for Laravel Rust.
A port of `spatie/laravel-honeypot`.

## Install

```toml
[dependencies]
rupirate-honeypot = { path = "../rupirate/rupirate-honeypot" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_honeypot::HoneypotServiceProvider);
})
```

## Usage

Render the honeypot fields into your form (a hidden field bots fill
in, plus a signed timestamp):

```rust
use laravel::container::Inject;
use rupirate_honeypot::Honeypot;

async fn show_form(honeypot: Inject<Honeypot>) -> Html {
    Html::raw(format!("<form method=\"post\" action=\"/contact\">{}<button>Send</button></form>", honeypot.render()))
}
```

Protect the route that accepts the form with the middleware — it
rejects submissions with a filled honeypot field, a missing or
tampered time token, a submission faster than a human could type, or
a stale form (all with `422`):

```rust
use rupirate_honeypot::validate_honeypot;

route.post("/contact", contact::store).middleware(validate_honeypot);
```

Or validate manually in a handler:

```rust
let fields: std::collections::HashMap<String, String> = request.parse().unwrap_or_default();
honeypot.validate(&fields)?; // Err(HoneypotError) on spam
```

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `HONEYPOT_ENABLED` | `true` | Whether the check runs |
| `HONEYPOT_FIELD` | `extra_email` | Honeypot field name (must stay empty) |
| `HONEYPOT_TIME_FIELD` | `honeypot_time` | Signed timestamp field name |
| `HONEYPOT_MIN_SECONDS` | `3` | Minimum seconds between render and submit |
| `HONEYPOT_MAX_SECONDS` | `7200` | Maximum form age in seconds |
| `HONEYPOT_SECRET` | _(random per process)_ | HMAC secret for the time token — set it in production so tokens survive restarts and work across servers |
