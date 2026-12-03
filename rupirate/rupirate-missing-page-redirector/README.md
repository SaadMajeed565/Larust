# rupirate-missing-page-redirector

Redirect rules for missing pages, for Laravel Rust.
A port of `spatie/laravel-missing-page-redirector`.

## Install

```toml
[dependencies]
rupirate-missing-page-redirector = { path = "../rupirate/rupirate-missing-page-redirector" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_missing_page_redirector::MissingPageRedirectorServiceProvider);
})
```

## Usage

Attach the middleware to the routes (or route groups) whose 404s
should be redirected:

```rust
use rupirate_missing_page_redirector::redirect_missing_pages;

route.get("/old", handler).middleware(redirect_missing_pages);
```

Define rules in the environment as a JSON array:

```sh
MISSING_PAGE_REDIRECTOR_RULES='[{"from":"/old-page","to":"/new-page","status":301},{"from":"/blog/*","to":"/news/*","status":302}]'
```

`from` matches exactly, or with one `*` wildcard whose capture is
substituted into `to` (also at its `*`). `status` is 301 (permanent,
the default) or 302 (temporary). Rules are checked in order; the
first match wins.

Rules can also be added at runtime:

```rust
let redirector = app.resolve::<Redirector>().await;
redirector.register(RedirectRule::new("/old", "/new"));
```

## Database-backed rules

The package ships a `redirects` migration (`old_url`, `new_url`,
`status_code`). Run the app's migrations, then load the table's rows
into the redirector (e.g. in a boot hook or command) with
`Redirector::register` per row.

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `MISSING_PAGE_REDIRECTOR_RULES` | `[]` | JSON array of `{"from", "to", "status"}` rules |
