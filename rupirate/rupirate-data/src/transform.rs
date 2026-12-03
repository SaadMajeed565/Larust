use serde_json::{Map, Value};

use crate::Data;

/// Reshape a data object's JSON: keep only some fields, drop others,
/// rename keys. Mirrors spatie/laravel-data's include/exclude
/// transformers, on plain JSON values.
///
/// ```rust
/// use rupirate_data::Transform;
/// use serde_json::json;
///
/// let value = Transform::new()
///     .only(["name", "email"])
///     .rename("email", "contact_email")
///     .apply(json!({"name": "Simon", "email": "s@x.co", "age": 30}));
/// assert_eq!(value, json!({"name": "Simon", "contact_email": "s@x.co"}));
/// ```
#[derive(Clone, Debug, Default)]
pub struct Transform {
    only: Option<Vec<String>>,
    except: Vec<String>,
    rename: Vec<(String, String)>,
}

impl Transform {
    pub fn new() -> Self {
        Self::default()
    }

    /// Keep only these top-level fields.
    pub fn only(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.only = Some(fields.into_iter().map(Into::into).collect());
        self
    }

    /// Drop these top-level fields.
    pub fn except(mut self, fields: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.except = fields.into_iter().map(Into::into).collect();
        self
    }

    /// Rename a top-level field.
    pub fn rename(mut self, from: impl Into<String>, to: impl Into<String>) -> Self {
        self.rename.push((from.into(), to.into()));
        self
    }

    /// Apply the transform to a JSON value. Non-objects pass through
    /// unchanged. Order: `only`, then `except`, then `rename`.
    pub fn apply(&self, value: Value) -> Value {
        let Value::Object(mut object) = value else {
            return value;
        };
        if let Some(only) = &self.only {
            object.retain(|key, _| only.iter().any(|field| field == key));
        }
        for field in &self.except {
            object.remove(field);
        }
        for (from, to) in &self.rename {
            if let Some(value) = object.remove(from) {
                object.insert(to.clone(), value);
            }
        }
        Value::Object(object)
    }

    /// Serialize a data object and apply the transform to it.
    pub fn apply_to<T: Data>(&self, data: &T) -> Value {
        self.apply(data.to_value())
    }
}

/// A JSON object as a plain map, for hand-built payloads.
pub type Object = Map<String, Value>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_except_rename_compose() {
        let value = Transform::new()
            .only(["name", "email", "age"])
            .except(["age"])
            .rename("email", "contact_email")
            .apply(json!({"name": "Simon", "email": "s@x.co", "age": 30, "role": "admin"}));
        assert_eq!(value, json!({"name": "Simon", "contact_email": "s@x.co"}));
    }

    #[test]
    fn non_objects_pass_through() {
        assert_eq!(
            Transform::new().only(["a"]).apply(json!([1, 2])),
            json!([1, 2])
        );
    }
}
