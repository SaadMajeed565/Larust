# rupirate-package-tools

Fluent package scaffolding for Laravel Rust — the Rust version of Spatie's
`spatie/laravel-package-tools`. Describe a package with a builder, scaffold
a complete, working crate from it.

## Install

```toml
[dependencies]
rupirate-package-tools = { path = "../rupirate/rupirate-package-tools" }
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
    providers.add(rupirate_package_tools::PackageToolsServiceProvider);
})
```

## Usage

From Rust:

```rust
use rupirate_package_tools::Package;

Package::new("rupirate-settings")
    .description("Typed settings for Laravel Rust.")
    .has_config_file()
    .has_commands()
    .has_views()
    .has_migrations()
    .scaffold("rupirate-settings")?;
```

From the console:

```bash
laravel package:make rupirate-settings --config --commands --views --migrations
laravel package:make rupirate-widget --path /tmp/packages --routes --models
```

`package:make` writes a crate that follows the locked rupirate format:
workspace-style `Cargo.toml` (`laravel-rust`, `default-features = false`,
only the features the package uses), a thin `ServiceProvider`, a config
`Section` when `--config` is given, commands/routes/models/views/
migrations when their flags are given, plus `tests/package.rs`,
`README.md`, and `CHANGELOG.md`.

## Builder API

| Method | What it adds |
|---|---|
| `description(..)` / `license(..)` / `author(..)` | Crate metadata |
| `has_config_file()` | `src/config.rs` (`Section` with env defaults) |
| `has_views()` | `resources/views/` (MiniJinja feature) |
| `has_migrations()` | `database/migrations/` + `build.rs` (database feature) |
| `has_commands()` | `src/commands.rs` (`#[command]` functions) |
| `has_routes()` | `src/http.rs` + a `GET /<name>` route |
| `has_models()` | `src/models.rs` (`#[model]`, database feature) |

`scaffold(dir)` returns the files written. `Package::validate()` rejects
names that aren't valid crate names (lowercase, digits, hyphens).

## Config

| Setting | Env | Default |
|---|---|---|
| `namespace` | `PACKAGE_TOOLS_NAMESPACE` | `rupirate` |
| `license` | `PACKAGE_TOOLS_LICENSE` | `MIT` |
| `author` | `PACKAGE_TOOLS_AUTHOR` | _(empty)_ |
