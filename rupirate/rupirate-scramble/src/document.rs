//! The OpenAPI 3.1 document model.
//!
//! Plain serde structs, serialized with `serde_json`. Schemas inside the
//! document are JSON Schema values (OpenAPI 3.1 is JSON Schema), so an app
//! can attach a schema derived with `schemars` to any operation.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An OpenAPI 3.1 document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenApi {
    pub openapi: String,
    pub info: Info,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<Server>,
    pub paths: BTreeMap<String, PathItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub components: Option<Components>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub security: Vec<BTreeMap<String, Vec<String>>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<Tag>,
}

impl OpenApi {
    pub fn new(info: Info) -> Self {
        Self {
            openapi: "3.1.0".to_owned(),
            info,
            servers: Vec::new(),
            paths: BTreeMap::new(),
            components: None,
            security: Vec::new(),
            tags: Vec::new(),
        }
    }

    /// Serialize the document to pretty JSON, as `scramble:export` writes it.
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("an OpenAPI document always serializes")
    }
}

/// The document's `info` block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    pub title: String,
    pub version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

/// One entry of the document's `servers` block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Server {
    pub url: String,
}

/// One entry of the document's `tags` block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
}

/// The operations on one path, keyed by HTTP method.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PathItem {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub get: Option<Operation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub put: Option<Operation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post: Option<Operation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete: Option<Operation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Operation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub patch: Option<Operation>,
}

impl PathItem {
    /// Set the operation for `method` (`get`, `post`, ...). Unknown methods
    /// are ignored: OpenAPI has no slot for them.
    pub fn set(&mut self, method: &str, operation: Operation) {
        match method {
            "get" => self.get = Some(operation),
            "put" => self.put = Some(operation),
            "post" => self.post = Some(operation),
            "delete" => self.delete = Some(operation),
            "options" => self.options = Some(operation),
            "patch" => self.patch = Some(operation),
            _ => {}
        }
    }
}

/// The document's `components` block.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Components {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub schemas: BTreeMap<String, Value>,
    #[serde(
        default,
        rename = "securitySchemes",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub security_schemes: BTreeMap<String, Value>,
}

/// One operation: what an app registers for a handler, and what the
/// generator writes into the document.
///
/// A route always contributes its path parameters and a default
/// `operationId`; everything else comes from what the app registers here.
/// Fields the app leaves empty stay out of the document.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Operation {
    #[serde(rename = "operationId", skip_serializing_if = "Option::is_none")]
    pub operation_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    #[serde(rename = "requestBody", skip_serializing_if = "Option::is_none")]
    pub request_body: Option<RequestBody>,
    pub responses: BTreeMap<String, Response>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deprecated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub security: Vec<BTreeMap<String, Vec<String>>>,
}

impl Operation {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn operation_id(mut self, operation_id: impl Into<String>) -> Self {
        self.operation_id = Some(operation_id.into());
        self
    }

    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    pub fn deprecated(mut self) -> Self {
        self.deprecated = true;
        self
    }

    /// Add a parameter. A parameter the route itself contributes (a path
    /// parameter) is replaced when this one has the same name and location.
    pub fn parameter(mut self, parameter: Parameter) -> Self {
        if let Some(existing) = self
            .parameters
            .iter_mut()
            .find(|p| p.name == parameter.name && p.location == parameter.location)
        {
            *existing = parameter;
        } else {
            self.parameters.push(parameter);
        }
        self
    }

    /// A query parameter whose schema comes from a `schemars` type.
    pub fn query_param<T: schemars::JsonSchema>(self, name: &str) -> Self {
        self.parameter(Parameter::query::<T>(name))
    }

    /// The request body, as JSON described by a `schemars` type.
    pub fn request_body<T: schemars::JsonSchema>(mut self) -> Self {
        self.request_body = Some(RequestBody {
            description: None,
            required: true,
            content: BTreeMap::from([(
                "application/json".to_owned(),
                MediaType {
                    schema: crate::schema::schema_for::<T>(),
                },
            )]),
        });
        self
    }

    /// One response, with no body.
    pub fn response(mut self, status: u16, description: impl Into<String>) -> Self {
        self.responses.insert(
            status.to_string(),
            Response {
                description: description.into(),
                content: None,
            },
        );
        self
    }

    /// One response whose JSON body is described by a `schemars` type.
    pub fn responds<T: schemars::JsonSchema>(
        mut self,
        status: u16,
        description: impl Into<String>,
    ) -> Self {
        self.responses.insert(
            status.to_string(),
            Response {
                description: description.into(),
                content: Some(BTreeMap::from([(
                    "application/json".to_owned(),
                    MediaType {
                        schema: crate::schema::schema_for::<T>(),
                    },
                )])),
            },
        );
        self
    }

    /// Require the `bearerAuth` security scheme for this operation.
    pub fn requires_bearer_auth(mut self) -> Self {
        self.security = vec![BTreeMap::from([(
            "bearerAuth".to_owned(),
            Vec::<String>::new(),
        )])];
        self
    }
}

/// One operation parameter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Parameter {
    pub name: String,
    #[serde(rename = "in")]
    pub location: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub schema: Value,
}

impl Parameter {
    /// A path parameter, always required, of type string.
    pub fn path(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            location: "path".to_owned(),
            required: true,
            description: None,
            schema: serde_json::json!({ "type": "string" }),
        }
    }

    /// A query parameter whose schema comes from a `schemars` type.
    pub fn query<T: schemars::JsonSchema>(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            location: "query".to_owned(),
            required: false,
            description: None,
            schema: crate::schema::schema_for::<T>(),
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }
}

/// An operation's request body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
    pub content: BTreeMap<String, MediaType>,
}

/// One response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<BTreeMap<String, MediaType>>,
}

/// One media type entry: just its schema.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaType {
    pub schema: Value,
}
