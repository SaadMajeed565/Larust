# rupirate-translatable

Translatable model fields via JSON-column translations for Laravel
Rust — Spatie `spatie/laravel-translatable` style.

## Install

```toml
[dependencies]
rupirate-translatable = { path = "../rupirate/rupirate-translatable" }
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
    providers.add(rupirate_translatable::TranslatableServiceProvider);
})
```

## Usage

Store one JSON object per translatable field. `Translations` (one
field) and `TranslatableFields` (all fields of a model) are both
usable directly as `#[model]` field types — the `db::Json` derive
binds them as JSON:

```rust
use laravel::model::model;
use rupirate_translatable::TranslatableFields;

#[model]
pub struct Product {
    pub id: i64,
    pub translations: TranslatableFields,
    // ...timestamps
}
```

Add the trait to your models:

```rust
use rupirate_translatable::HasTranslations;

impl HasTranslations for Product {
    fn translatable(&self) -> &TranslatableFields { &self.translations }
    fn translatable_mut(&mut self) -> &mut TranslatableFields { &mut self.translations }
}

product.set_translation("name", "en", "Red ball");
product.set_translation("name", "fr", "Ballon rouge");
product.get_translation("name", "fr", "en"); // Some("Ballon rouge")
product.get_translation("name", "de", "en"); // Some("Red ball") — fallback
product.translation_locales("name");         // ["en", "fr"]
```

Reading falls back: requested locale → fallback locale → first
available translation. Setting an empty value removes that locale.

Or use the service, which holds the configured locales:

```rust
let service = app.resolve::<TranslatableService>().await;
service.translate(&product.translations, "name");        // default locale
service.translate_in(&product.translations, "name", "fr");
```

## Commands

```bash
laravel translatable:locales   # show the configured locales
```

## Config

| Setting | Env | Default |
|---|---|---|
| `default_locale` | `TRANSLATABLE_DEFAULT_LOCALE` | `en` |
| `fallback_locale` | `TRANSLATABLE_FALLBACK_LOCALE` | `en` |
