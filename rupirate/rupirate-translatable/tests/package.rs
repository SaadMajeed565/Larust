use laravel::testing::MakesConsoleRequests;
use laravel::Application;
use rupirate_translatable::{
    HasTranslations, TranslatableConfig, TranslatableFields, TranslatableService,
    TranslatableServiceProvider, Translations,
};

/// A model for `HasTranslations` tests.
struct Product {
    translations: TranslatableFields,
}

impl HasTranslations for Product {
    fn translatable(&self) -> &TranslatableFields {
        &self.translations
    }

    fn translatable_mut(&mut self) -> &mut TranslatableFields {
        &mut self.translations
    }
}

/// Minimal test application: testing env + the translatable provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(TranslatableServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn translatable_service_is_registered(app: Application) {
    let service = app.resolve::<TranslatableService>().await;
    assert_eq!(service.default_locale(), "en");
    assert_eq!(service.fallback_locale(), "en");
}

#[laravel::test(app = create)]
async fn config_defaults_come_from_the_section(app: Application) {
    let config = app.config().section::<TranslatableConfig>();
    assert_eq!(config.default_locale, "en");
    assert_eq!(config.fallback_locale, "en");
}

#[laravel::test(app = create)]
async fn has_translations_trait_on_a_model(app: Application) {
    let service = app.resolve::<TranslatableService>().await;
    let mut product = Product {
        translations: TranslatableFields::new(),
    };
    product.set_translation("name", "en", "Red ball");
    product.set_translation("name", "fr", "Ballon rouge");
    assert_eq!(
        product.get_translation("name", "fr", "en"),
        Some("Ballon rouge")
    );
    // Missing locale falls back to the configured fallback.
    assert_eq!(
        service.translate_in(&product.translations, "name", "de"),
        Some("Red ball")
    );
    assert_eq!(product.translation_locales("name"), vec!["en", "fr"]);
    product.forget_translation("name", "fr");
    assert_eq!(product.translation_locales("name"), vec!["en"]);
}

#[laravel::test(app = create)]
async fn translations_usable_as_a_json_column_type(app: Application) {
    // The `db::Json` derive makes `Translations` a valid JSON column
    // value: it serializes to the JSON the database stores.
    let translations = Translations::from_pairs([("en", "Hello")]);
    let json = serde_json::to_string(&translations).unwrap();
    assert_eq!(json, r#"{"en":"Hello"}"#);
    let _ = app;
}

#[laravel::test(app = create)]
async fn locales_command_shows_configured_locales(app: Application) {
    app.command("translatable:locales")
        .await
        .assert_successful()
        .assert_output_contains("Default locale: en")
        .assert_output_contains("Fallback locale: en");
}
