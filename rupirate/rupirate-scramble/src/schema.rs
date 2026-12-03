//! JSON Schema generation from Rust types, via `schemars`.
//!
//! OpenAPI 3.1 is JSON Schema, so a `schemars`-derived schema slots
//! straight into the document. Two cleanups happen here and in the
//! generator: the `$schema` key (a JSON Schema draft marker, not an
//! OpenAPI field) is dropped, and `$defs` are hoisted into the document's
//! `components.schemas` by [`crate::generator::normalize`].

use serde_json::Value;

/// The JSON Schema for `T`, as a value, without the `$schema` marker.
///
/// Nested types land in a `$defs` object inside the returned value; the
/// generator hoists those into `components.schemas` and rewrites their
/// `#/$defs/…` references.
pub fn schema_for<T: schemars::JsonSchema>() -> Value {
    let schema = schemars::schema_for!(T);
    let mut value = serde_json::to_value(schema).expect("a schemars schema always serializes");
    if let Value::Object(map) = &mut value {
        map.remove("$schema");
    }
    value
}
