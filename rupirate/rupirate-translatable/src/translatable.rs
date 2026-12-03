use std::collections::BTreeMap;

use laravel::db;
use serde::{Deserialize, Serialize};

use crate::config::TranslatableConfig;

/// One field's translations: locale → text.
///
/// Stored as a JSON object in the database, e.g.
/// `{"en": "Red ball", "fr": "Ballon rouge"}`. Usable directly as a
/// `#[model]` field type (the `db::Json` derive binds it as JSON).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, db::Json)]
#[serde(transparent)]
pub struct Translations(pub BTreeMap<String, String>);

impl Translations {
    /// Empty translations.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build from locale/value pairs.
    pub fn from_pairs(
        pairs: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>,
    ) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        )
    }

    /// Read a locale, falling back: requested → `fallback_locale` →
    /// first available (alphabetically first locale).
    pub fn get(&self, locale: &str, fallback_locale: &str) -> Option<&str> {
        self.0
            .get(locale)
            .or_else(|| self.0.get(fallback_locale))
            .or_else(|| self.0.values().next())
            .map(String::as_str)
    }

    /// Set a locale's text (empty text removes the locale).
    pub fn set(&mut self, locale: &str, value: impl Into<String>) {
        let value = value.into();
        if value.is_empty() {
            self.0.remove(locale);
        } else {
            self.0.insert(locale.to_string(), value);
        }
    }

    /// Remove a locale's translation.
    pub fn forget(&mut self, locale: &str) {
        self.0.remove(locale);
    }

    /// Locales with a translation, in alphabetical order.
    pub fn locales(&self) -> Vec<&str> {
        self.0.keys().map(String::as_str).collect()
    }

    /// `true` when no locale has a translation.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of locales with a translation.
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// All translatable fields of one model: field name → translations.
///
/// Stored as one JSON object in the database, e.g.
/// `{"name": {"en": "Red ball"}, "description": {"en": "…"}}`.
/// Usable directly as a `#[model]` field type.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, db::Json)]
#[serde(transparent)]
pub struct TranslatableFields(pub BTreeMap<String, Translations>);

impl TranslatableFields {
    /// Empty fields.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read a field in a locale, with the fallback chain
    /// (requested → `fallback_locale` → first available).
    pub fn get(&self, field: &str, locale: &str, fallback_locale: &str) -> Option<&str> {
        self.0.get(field)?.get(locale, fallback_locale)
    }

    /// Set a field's translation in a locale.
    pub fn set(&mut self, field: &str, locale: &str, value: impl Into<String>) {
        self.0
            .entry(field.to_string())
            .or_default()
            .set(locale, value);
    }

    /// Remove a field's translation in a locale.
    pub fn forget(&mut self, field: &str, locale: &str) {
        if let Some(translations) = self.0.get_mut(field) {
            translations.forget(locale);
            if translations.is_empty() {
                self.0.remove(field);
            }
        }
    }

    /// Locales with a translation for a field.
    pub fn locales(&self, field: &str) -> Vec<&str> {
        self.0
            .get(field)
            .map(Translations::locales)
            .unwrap_or_default()
    }

    /// Fields that have at least one translation.
    pub fn fields(&self) -> Vec<&str> {
        self.0.keys().map(String::as_str).collect()
    }
}

/// Add translations to your own models.
///
/// ```ignore
/// impl HasTranslations for Product {
///     fn translatable(&self) -> &TranslatableFields { &self.translations }
///     fn translatable_mut(&mut self) -> &mut TranslatableFields { &mut self.translations }
/// }
/// ```
pub trait HasTranslations {
    /// The model's translations.
    fn translatable(&self) -> &TranslatableFields;
    /// The model's translations, mutably.
    fn translatable_mut(&mut self) -> &mut TranslatableFields;

    /// Read a field in a locale (`fallback_locale` is tried next,
    /// then the first available translation).
    fn get_translation(&self, field: &str, locale: &str, fallback_locale: &str) -> Option<&str> {
        self.translatable().get(field, locale, fallback_locale)
    }

    /// Set a field's translation in a locale.
    fn set_translation(&mut self, field: &str, locale: &str, value: impl Into<String>) {
        self.translatable_mut().set(field, locale, value);
    }

    /// Remove a field's translation in a locale.
    fn forget_translation(&mut self, field: &str, locale: &str) {
        self.translatable_mut().forget(field, locale);
    }

    /// Locales with a translation for a field.
    fn translation_locales(&self, field: &str) -> Vec<&str> {
        self.translatable().locales(field)
    }
}

/// Service form of the translation helpers, holding the configured
/// default and fallback locales.
#[derive(Clone)]
pub struct TranslatableService {
    default_locale: String,
    fallback_locale: String,
}

impl TranslatableService {
    /// Build from the package config section.
    pub fn new(config: &TranslatableConfig) -> Self {
        Self {
            default_locale: config.default_locale.clone(),
            fallback_locale: config.fallback_locale.clone(),
        }
    }

    /// The locale used when a translation is read without one.
    pub fn default_locale(&self) -> &str {
        &self.default_locale
    }

    /// The locale tried when the requested one has no translation.
    pub fn fallback_locale(&self) -> &str {
        &self.fallback_locale
    }

    /// Read a field in the default locale.
    pub fn translate<'a>(&self, fields: &'a TranslatableFields, field: &str) -> Option<&'a str> {
        fields.get(field, &self.default_locale, &self.fallback_locale)
    }

    /// Read a field in a locale.
    pub fn translate_in<'a>(
        &self,
        fields: &'a TranslatableFields,
        field: &str,
        locale: &str,
    ) -> Option<&'a str> {
        fields.get(field, locale, &self.fallback_locale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_chain_locale_then_fallback_then_first() {
        let t = Translations::from_pairs([("en", "Red ball"), ("fr", "Ballon rouge")]);
        assert_eq!(t.get("fr", "en"), Some("Ballon rouge"));
        assert_eq!(t.get("de", "en"), Some("Red ball")); // fallback locale
        assert_eq!(t.get("de", "it"), Some("Red ball")); // first available
        assert_eq!(t.get("de", "en").unwrap(), "Red ball");
        let empty = Translations::new();
        assert_eq!(empty.get("en", "en"), None);
    }

    #[test]
    fn set_forget_and_locales() {
        let mut t = Translations::new();
        t.set("en", "Hello");
        t.set("fr", "Bonjour");
        assert_eq!(t.locales(), vec!["en", "fr"]);
        t.set("fr", ""); // empty text removes the locale
        assert_eq!(t.locales(), vec!["en"]);
        t.forget("en");
        assert!(t.is_empty());
    }

    #[test]
    fn serde_round_trip() {
        let t = Translations::from_pairs([("en", "Hello"), ("fr", "Bonjour")]);
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(json, r#"{"en":"Hello","fr":"Bonjour"}"#);
        let back: Translations = serde_json::from_str(&json).unwrap();
        assert_eq!(back, t);
    }

    #[test]
    fn fields_hold_several_translatable_fields() {
        let mut fields = TranslatableFields::new();
        fields.set("name", "en", "Red ball");
        fields.set("name", "fr", "Ballon rouge");
        fields.set("description", "en", "A bouncy ball.");
        assert_eq!(fields.get("name", "fr", "en"), Some("Ballon rouge"));
        assert_eq!(
            fields.get("description", "fr", "en"),
            Some("A bouncy ball.")
        );
        assert_eq!(fields.locales("name"), vec!["en", "fr"]);
        assert_eq!(fields.fields(), vec!["description", "name"]);
        fields.forget("name", "fr");
        assert_eq!(fields.get("name", "fr", "en"), Some("Red ball"));
        let json = serde_json::to_string(&fields).unwrap();
        let back: TranslatableFields = serde_json::from_str(&json).unwrap();
        assert_eq!(back, fields);
    }

    #[test]
    fn service_uses_configured_locales() {
        let service = TranslatableService::new(&TranslatableConfig {
            default_locale: "fr".to_string(),
            fallback_locale: "en".to_string(),
        });
        let mut fields = TranslatableFields::new();
        fields.set("name", "en", "Red ball");
        fields.set("name", "fr", "Ballon rouge");
        assert_eq!(service.translate(&fields, "name"), Some("Ballon rouge"));
        assert_eq!(
            service.translate_in(&fields, "name", "de"),
            Some("Red ball")
        );
    }
}
