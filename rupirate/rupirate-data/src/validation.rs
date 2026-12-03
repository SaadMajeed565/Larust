use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;

/// A custom validation check: returns an error message, or `None`
/// when the value is fine.
pub type CustomCheck = Arc<dyn Fn(&Value) -> Option<String> + Send + Sync>;

/// One validation rule for a field's value, in Laravel's language
/// (`required`, `string`, `min:8`, `email`, ...).
pub enum Rule {
    /// The field must be present and not empty.
    Required,
    /// A null value skips every other rule for the field.
    Nullable,
    String,
    Integer,
    Number,
    Boolean,
    Array,
    Object,
    /// Strings: at least this many characters. Arrays: at least this many items.
    MinLength(usize),
    /// Strings: at most this many characters. Arrays: at most this many items.
    MaxLength(usize),
    /// Numbers: at least this value.
    Min(f64),
    /// Numbers: at most this value.
    Max(f64),
    Email,
    Url,
    /// The value, as a string, must be one of these.
    In(Vec<String>),
    StartsWith(String),
    EndsWith(String),
    /// The string must match this regular expression.
    Regex(String),
    /// A custom check: `name` shows up in debug output, the closure
    /// returns an error message (or `None` when the value is fine).
    Custom(String, CustomCheck),
}

impl Rule {
    /// Build a [`Rule::Custom`] from a name and a closure.
    pub fn custom(
        name: impl Into<String>,
        check: impl Fn(&Value) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Rule::Custom(name.into(), Arc::new(check))
    }

    /// Check one value. Returns the error message, or `None` when the
    /// value passes. Rules that don't apply to the value's type (a
    /// `MinLength` on a number) pass silently — the type rule reports it.
    pub fn check(&self, field: &str, value: &Value) -> Option<String> {
        match self {
            Rule::Required => {
                if value.is_null() || value.as_str() == Some("") {
                    Some(format!("The {field} field is required."))
                } else {
                    None
                }
            }
            Rule::Nullable => None,
            Rule::String => {
                if value.is_string() {
                    None
                } else {
                    Some(format!("The {field} field must be a string."))
                }
            }
            Rule::Integer => {
                if value.as_i64().is_some() || value.as_u64().is_some() {
                    None
                } else {
                    Some(format!("The {field} field must be an integer."))
                }
            }
            Rule::Number => {
                if value.is_number() {
                    None
                } else {
                    Some(format!("The {field} field must be a number."))
                }
            }
            Rule::Boolean => {
                if value.is_boolean() {
                    None
                } else {
                    Some(format!("The {field} field must be true or false."))
                }
            }
            Rule::Array => {
                if value.is_array() {
                    None
                } else {
                    Some(format!("The {field} field must be an array."))
                }
            }
            Rule::Object => {
                if value.is_object() {
                    None
                } else {
                    Some(format!("The {field} field must be an object."))
                }
            }
            Rule::MinLength(min) => match value {
                Value::String(text) if text.chars().count() < *min => Some(format!(
                    "The {field} field must be at least {min} characters."
                )),
                Value::Array(items) if items.len() < *min => {
                    Some(format!("The {field} field must have at least {min} items."))
                }
                _ => None,
            },
            Rule::MaxLength(max) => match value {
                Value::String(text) if text.chars().count() > *max => Some(format!(
                    "The {field} field must not be greater than {max} characters."
                )),
                Value::Array(items) if items.len() > *max => Some(format!(
                    "The {field} field must not have more than {max} items."
                )),
                _ => None,
            },
            Rule::Min(min) => match value.as_f64() {
                Some(number) if number < *min => {
                    Some(format!("The {field} field must be at least {min}."))
                }
                _ => None,
            },
            Rule::Max(max) => match value.as_f64() {
                Some(number) if number > *max => {
                    Some(format!("The {field} field must not be greater than {max}."))
                }
                _ => None,
            },
            Rule::Email => match value.as_str() {
                Some(text) if !looks_like_email(text) => {
                    Some(format!("The {field} field must be a valid email address."))
                }
                _ => None,
            },
            Rule::Url => match value.as_str() {
                Some(text) if !(text.starts_with("http://") || text.starts_with("https://")) => {
                    Some(format!("The {field} field must be a valid URL."))
                }
                _ => None,
            },
            Rule::In(allowed) => {
                let text = match value {
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                if allowed.iter().any(|item| item == &text) {
                    None
                } else {
                    Some(format!(
                        "The selected {field} is invalid. Allowed: {}.",
                        allowed.join(", ")
                    ))
                }
            }
            Rule::StartsWith(prefix) => match value.as_str() {
                Some(text) if !text.starts_with(prefix.as_str()) => {
                    Some(format!("The {field} field must start with {prefix}."))
                }
                _ => None,
            },
            Rule::EndsWith(suffix) => match value.as_str() {
                Some(text) if !text.ends_with(suffix.as_str()) => {
                    Some(format!("The {field} field must end with {suffix}."))
                }
                _ => None,
            },
            Rule::Regex(pattern) => match regex::Regex::new(pattern) {
                Ok(regex) => match value.as_str() {
                    Some(text) if !regex.is_match(text) => {
                        Some(format!("The {field} field format is invalid."))
                    }
                    _ => None,
                },
                Err(_) => Some(format!(
                    "The {field} field has an invalid regular expression."
                )),
            },
            Rule::Custom(_, check) => check(value),
        }
    }
}

impl std::fmt::Debug for Rule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Rule::Required => f.write_str("Required"),
            Rule::Nullable => f.write_str("Nullable"),
            Rule::String => f.write_str("String"),
            Rule::Integer => f.write_str("Integer"),
            Rule::Number => f.write_str("Number"),
            Rule::Boolean => f.write_str("Boolean"),
            Rule::Array => f.write_str("Array"),
            Rule::Object => f.write_str("Object"),
            Rule::MinLength(n) => write!(f, "MinLength({n})"),
            Rule::MaxLength(n) => write!(f, "MaxLength({n})"),
            Rule::Min(n) => write!(f, "Min({n})"),
            Rule::Max(n) => write!(f, "Max({n})"),
            Rule::Email => f.write_str("Email"),
            Rule::Url => f.write_str("Url"),
            Rule::In(values) => write!(f, "In({values:?})"),
            Rule::StartsWith(prefix) => write!(f, "StartsWith({prefix:?})"),
            Rule::EndsWith(suffix) => write!(f, "EndsWith({suffix:?})"),
            Rule::Regex(pattern) => write!(f, "Regex({pattern:?})"),
            Rule::Custom(name, _) => write!(f, "Custom({name:?})"),
        }
    }
}

/// One `@`, a non-empty local part, a domain with a dot. Not a full
/// RFC check — enough to catch typos, which is what validation is for.
fn looks_like_email(text: &str) -> bool {
    if text.contains(' ') || text.matches('@').count() != 1 {
        return false;
    }
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
}

/// The rules for a whole object: field name (dot paths like
/// `address.city` work) → its rules.
#[derive(Debug, Default)]
pub struct Rules {
    fields: BTreeMap<String, Vec<Rule>>,
}

impl Rules {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the rules for one field, replacing any already set.
    pub fn field(
        mut self,
        field: impl Into<String>,
        rules: impl IntoIterator<Item = Rule>,
    ) -> Self {
        self.fields
            .insert(field.into(), rules.into_iter().collect());
        self
    }

    /// Add one rule to a field's list.
    pub fn add(mut self, field: impl Into<String>, rule: Rule) -> Self {
        self.fields.entry(field.into()).or_default().push(rule);
        self
    }

    pub fn get(&self, field: &str) -> Option<&[Rule]> {
        self.fields.get(field).map(Vec::as_slice)
    }

    pub fn fields(&self) -> impl Iterator<Item = (&String, &Vec<Rule>)> {
        self.fields.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

/// The validation failures for an object: field → its messages.
#[derive(Clone, Debug, Default)]
pub struct ValidationErrors {
    errors: BTreeMap<String, Vec<String>>,
}

impl ValidationErrors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.errors
            .entry(field.into())
            .or_default()
            .push(message.into());
    }

    pub fn get(&self, field: &str) -> Option<&[String]> {
        self.errors.get(field).map(Vec::as_slice)
    }

    pub fn first(&self, field: &str) -> Option<&str> {
        self.get(field)
            .and_then(|messages| messages.first().map(String::as_str))
    }

    pub fn fields(&self) -> impl Iterator<Item = (&String, &Vec<String>)> {
        self.errors.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// Every message as `field: message`, in field order.
    pub fn messages(&self) -> Vec<String> {
        self.errors
            .iter()
            .flat_map(|(field, messages)| {
                messages
                    .iter()
                    .map(move |message| format!("{field}: {message}"))
            })
            .collect()
    }

    /// Merge another error set into this one.
    pub fn merge(&mut self, other: ValidationErrors) {
        for (field, messages) in other.errors {
            self.errors.entry(field).or_default().extend(messages);
        }
    }

    /// Prefix every field name — used by collections (`items.0.name`).
    pub fn prefixed(mut self, prefix: &str) -> Self {
        let errors = std::mem::take(&mut self.errors);
        self.errors = errors
            .into_iter()
            .map(|(field, messages)| (format!("{prefix}.{field}"), messages))
            .collect();
        self
    }
}

impl std::fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.messages().join("; "))
    }
}

impl std::error::Error for ValidationErrors {}

/// Validates a JSON value against a set of rules.
pub struct Validator;

impl Validator {
    /// Check `value` against `rules`. Missing fields read as `null`,
    /// so `Required` fails on them and the rest of the rules run on null
    /// (most pass silently; a `Nullable` field skips its other rules
    /// entirely when null).
    pub fn validate(value: &Value, rules: &Rules) -> Result<(), ValidationErrors> {
        let mut errors = ValidationErrors::new();
        for (field, field_rules) in rules.fields() {
            let field_value = Self::value_at(value, field).unwrap_or(&Value::Null);
            let nullable = field_rules
                .iter()
                .any(|rule| matches!(rule, Rule::Nullable));
            if nullable && field_value.is_null() {
                continue;
            }
            for rule in field_rules {
                if matches!(rule, Rule::Nullable) {
                    continue;
                }
                if let Some(message) = rule.check(field, field_value) {
                    errors.add(field, message);
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Read a value by dot path (`address.city`); `None` when any step
    /// is missing or not an object.
    fn value_at<'v>(value: &'v Value, path: &str) -> Option<&'v Value> {
        let mut current = value;
        for part in path.split('.') {
            current = current.as_object()?.get(part)?;
        }
        Some(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn validate(value: Value, rules: &Rules) -> Result<(), ValidationErrors> {
        Validator::validate(&value, rules)
    }

    #[test]
    fn required_fails_on_missing_and_empty() {
        let rules = Rules::new().field("name", [Rule::Required]);
        assert!(validate(json!({}), &rules).is_err());
        let rules = Rules::new().field("name", [Rule::Required]);
        assert!(validate(json!({"name": ""}), &rules).is_err());
        let rules = Rules::new().field("name", [Rule::Required]);
        assert!(validate(json!({"name": "Simon"}), &rules).is_ok());
    }

    #[test]
    fn nullable_skips_the_rest() {
        let rules = Rules::new().field("age", [Rule::Nullable, Rule::Integer, Rule::Min(0.0)]);
        assert!(validate(json!({"age": null}), &rules).is_ok());
        assert!(validate(json!({"age": -1}), &rules).is_err());
    }

    #[test]
    fn string_length_and_number_bounds() {
        let rules = Rules::new()
            .field(
                "name",
                [Rule::String, Rule::MinLength(2), Rule::MaxLength(3)],
            )
            .field("age", [Rule::Integer, Rule::Min(0.0), Rule::Max(150.0)]);
        assert!(validate(json!({"name": "Si", "age": 30}), &rules).is_ok());
        let errors = validate(json!({"name": "S", "age": 200}), &rules).unwrap_err();
        assert_eq!(errors.get("name").unwrap().len(), 1);
        assert_eq!(errors.get("age").unwrap().len(), 1);
    }

    #[test]
    fn email_url_and_in() {
        let rules = Rules::new()
            .field("email", [Rule::Email])
            .field("site", [Rule::Url])
            .field("role", [Rule::In(vec!["admin".into(), "user".into()])]);
        assert!(validate(
            json!({"email": "a@b.co", "site": "https://example.com", "role": "user"}),
            &rules
        )
        .is_ok());
        let errors = validate(
            json!({"email": "not-an-email", "site": "example.com", "role": "root"}),
            &rules,
        )
        .unwrap_err();
        assert_eq!(errors.messages().len(), 3);
    }

    #[test]
    fn dot_paths_reach_nested_fields() {
        let rules = Rules::new().field("address.city", [Rule::Required]);
        assert!(validate(json!({"address": {"city": "Oslo"}}), &rules).is_ok());
        assert!(validate(json!({"address": {}}), &rules).is_err());
    }

    #[test]
    fn regex_and_custom_rules() {
        let rules = Rules::new()
            .field("code", [Rule::Regex(r"^[A-Z]{3}-\d{2}$".into())])
            .field(
                "score",
                [Rule::custom("even", |value| {
                    let is_even = value.as_i64().is_some_and(|n| n % 2 == 0);
                    if is_even {
                        None
                    } else {
                        Some("The score field must be even.".into())
                    }
                })],
            );
        assert!(validate(json!({"code": "ABC-12", "score": 4}), &rules).is_ok());
        assert!(validate(json!({"code": "abc-12", "score": 3}), &rules).is_err());
    }

    #[test]
    fn errors_read_back_as_messages() {
        let errors = validate(
            json!({"name": ""}),
            &Rules::new().field("name", [Rule::Required, Rule::MinLength(2)]),
        )
        .unwrap_err();
        assert_eq!(errors.first("name"), Some("The name field is required."));
        assert_eq!(errors.messages().len(), 2);
        assert!(errors
            .to_string()
            .contains("name: The name field is required."));
    }
}
