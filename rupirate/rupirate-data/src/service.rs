use serde_json::Value;

use crate::{Data, DataConfig, Rules, Transform, ValidationErrors, Validator};

/// What can go wrong decoding a data object: bad JSON, or (with
/// `validate_on_decode`) a value that fails its rules.
#[derive(Debug)]
pub enum DataError {
    Json(serde_json::Error),
    Validation(ValidationErrors),
}

impl std::fmt::Display for DataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DataError::Json(error) => write!(f, "invalid JSON: {error}"),
            DataError::Validation(errors) => write!(f, "validation failed: {errors}"),
        }
    }
}

impl std::error::Error for DataError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            DataError::Json(error) => Some(error),
            DataError::Validation(errors) => Some(errors),
        }
    }
}

impl From<serde_json::Error> for DataError {
    fn from(error: serde_json::Error) -> Self {
        DataError::Json(error)
    }
}

impl From<ValidationErrors> for DataError {
    fn from(errors: ValidationErrors) -> Self {
        DataError::Validation(errors)
    }
}

/// The app-facing entry point: decode data objects (optionally
/// validating them, per config), validate raw values, transform them.
#[derive(Clone, Debug)]
pub struct DataService {
    config: DataConfig,
}

impl DataService {
    pub fn new(config: DataConfig) -> Self {
        Self { config }
    }

    /// The config this service was built with.
    pub fn config(&self) -> &DataConfig {
        &self.config
    }

    /// Validate a raw JSON value against a set of rules.
    pub fn validate(&self, value: &Value, rules: &Rules) -> Result<(), ValidationErrors> {
        Validator::validate(value, rules)
    }

    /// Decode a data object from a JSON value. When
    /// `validate_on_decode` is on, the decoded object is validated
    /// against its rules and an invalid one is an error.
    pub fn decode<T: Data>(&self, value: Value) -> Result<T, DataError> {
        let data = T::from_value(value)?;
        if self.config.validate_on_decode {
            data.validate()?;
        }
        Ok(data)
    }

    /// Decode a data object from a JSON string (same validation rule).
    pub fn decode_json<T: Data>(&self, json: &str) -> Result<T, DataError> {
        let data = T::from_json(json)?;
        if self.config.validate_on_decode {
            data.validate()?;
        }
        Ok(data)
    }

    /// Apply a transform to a JSON value.
    pub fn transform(&self, value: Value, transform: &Transform) -> Value {
        transform.apply(value)
    }
}
