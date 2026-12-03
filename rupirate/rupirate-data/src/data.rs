use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::{Rules, ValidationErrors, Validator};

/// A typed data object: a struct plus serde, validation rules, and
/// JSON in/out. Implement it with an empty block for the defaults, and
/// override `rules` when the object needs validation:
///
/// ```rust
/// use rupirate_data::{Data, Rule, Rules};
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize)]
/// struct UserData {
///     name: String,
///     email: String,
/// }
///
/// impl Data for UserData {
///     fn rules() -> Rules {
///         Rules::new()
///             .field("name", [Rule::Required])
///             .field("email", [Rule::Required, Rule::Email])
///     }
/// }
/// ```
pub trait Data: Serialize + DeserializeOwned + Sized {
    /// The validation rules for this object. Empty by default — an
    /// object with no rules always validates.
    fn rules() -> Rules {
        Rules::new()
    }

    /// Validate this object against its own rules.
    fn validate(&self) -> Result<(), ValidationErrors> {
        Validator::validate(&self.to_value(), &Self::rules())
    }

    /// Serialize to a JSON value.
    fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// Serialize to a compact JSON string.
    fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Serialize to a pretty-printed JSON string.
    fn to_pretty_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Deserialize from a JSON value.
    fn from_value(value: Value) -> Result<Self, serde_json::Error> {
        serde_json::from_value(value)
    }

    /// Deserialize from a JSON string.
    fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }
}
