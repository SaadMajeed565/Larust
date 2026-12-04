//! Turns a route table into an OpenAPI document.
//!
//! The generator is pure: it takes the framework's [`RouteInfo`] values and
//! the app's registered [`Operation`] metadata and returns an [`OpenApi`]
//! document. No framework state is read here, so it is unit-testable
//! without booting an application.

use std::collections::{BTreeMap, HashMap};

use laravel::routing::RouteInfo;
use serde_json::Value;

use crate::config::ScrambleConfig;
use crate::document::{Info, OpenApi, Operation, Parameter, Server};

/// Methods `route:any` expands to. `HEAD` is left out: every `GET` route
/// already answers `HEAD`, and documenting it adds noise.
const ANY_METHODS: [&str; 6] = ["get", "post", "put", "patch", "delete", "options"];

/// Optional path segments multiply documented paths exponentially; cap work
/// so a hostile route table cannot blow memory or CPU during export.
const MAX_URI_EXPANSIONS: usize = 64;

/// One route, in the shape the generator needs. The framework's
/// [`RouteInfo`] converts into this, which keeps the generator pure and
/// unit-testable without booting an application.
#[derive(Debug, Clone)]
pub struct DocumentedRoute {
    /// The HTTP methods, as `RouteInfo` reports them (`GET`, `ANY`, ...).
    pub methods: Vec<String>,
    /// The URI pattern, e.g. `/api/users/{id}`.
    pub uri: String,
    /// The handler's path, e.g. `app::http::handlers::users::show`.
    pub handler: String,
}

impl From<&RouteInfo> for DocumentedRoute {
    fn from(route: &RouteInfo) -> Self {
        Self {
            methods: route.methods.clone(),
            uri: route.uri.clone(),
            handler: route.handler.clone(),
        }
    }
}

/// Build an OpenAPI document from routes.
///
/// `operations` maps a handler path (as `RouteInfo::handler` reports it,
/// e.g. `app::http::handlers::users::show`) to the metadata the app
/// registered for that handler. Routes without metadata still appear, with
/// their path parameters and a default `operationId`.
pub fn generate(
    routes: &[DocumentedRoute],
    operations: &HashMap<String, Operation>,
    config: &ScrambleConfig,
) -> OpenApi {
    let mut document = OpenApi::new(Info {
        title: config.title.clone(),
        version: config.version.clone(),
        description: config.description.clone(),
    });
    document.servers = config
        .server_urls()
        .into_iter()
        .map(|url| Server { url })
        .collect();

    let excludes = config.exclude_patterns();
    let mut used_operation_ids: HashMap<String, usize> = HashMap::new();

    for route in routes {
        if excludes.iter().any(|pattern| excluded(&route.uri, pattern)) {
            continue;
        }
        for method in methods_of(route) {
            for uri in expand_optional_params(&route.uri) {
                let operation =
                    operation_for(route, &method, &uri, operations, &mut used_operation_ids);
                document
                    .paths
                    .entry(uri)
                    .or_default()
                    .set(&method, operation);
            }
        }
    }

    if config.bearer_auth {
        let mut components = document.components.take().unwrap_or_default();
        components.security_schemes.insert(
            "bearerAuth".to_owned(),
            serde_json::json!({ "type": "http", "scheme": "bearer", "bearerFormat": "JWT" }),
        );
        document.components = Some(components);
        document.security = vec![BTreeMap::from([(
            "bearerAuth".to_owned(),
            Vec::<String>::new(),
        )])];
    }

    collect_tags(&mut document);

    normalize(&mut document)
}

/// The HTTP methods a route documents.
fn methods_of(route: &DocumentedRoute) -> Vec<String> {
    let mut methods = Vec::new();
    for method in &route.methods {
        let lower = method.to_ascii_lowercase();
        if lower == "any" {
            methods.extend(ANY_METHODS.iter().map(|m| m.to_string()));
        } else if lower != "head" {
            methods.push(lower);
        }
    }
    methods.sort();
    methods.dedup();
    methods
}

/// Whether `uri` matches an exclude pattern: `prefix/*` matches a prefix,
/// anything else matches exactly. Trailing slashes on `uri` are ignored so
/// `/up` excludes `/up/` as well.
fn excluded(uri: &str, pattern: &str) -> bool {
    let uri = normalize_path_for_exclude(uri);
    match pattern.strip_suffix("/*") {
        Some(prefix) => uri == prefix || uri.starts_with(&format!("{prefix}/")),
        None => uri == pattern.trim_end_matches('/'),
    }
}

fn normalize_path_for_exclude(uri: &str) -> String {
  let trimmed = uri.trim_end_matches('/');
  if trimmed.is_empty() {
    "/".to_owned()
  } else {
    trimmed.to_owned()
  }
}

/// Expand optional path segments (`{id?}`) into one URI per combination:
/// `/users/{id?}` becomes `/users` and `/users/{id}`.
fn expand_optional_params(uri: &str) -> Vec<String> {
    let mut uris = vec![uri.to_owned()];
    for segment in uri
        .split('/')
        .filter(|s| s.starts_with('{') && s.ends_with("?}"))
    {
        let name = &segment[1..segment.len() - 2];
        let mut expanded = Vec::with_capacity(uris.len() * 2);
        for base in &uris {
            expanded.push(base.replace(segment, &format!("{{{name}}}")));
            expanded.push(remove_segment(base, segment));
        }
        uris = expanded;
        if uris.len() > MAX_URI_EXPANSIONS {
            return vec![uri.to_owned()];
        }
    }
    uris.sort();
    uris.dedup();
    uris
}

/// Remove one `/segment` from a URI, collapsing a doubled slash and
/// keeping `/` for the root.
fn remove_segment(uri: &str, segment: &str) -> String {
    let removed = uri.replacen(&format!("/{segment}"), "", 1);
    if removed.is_empty() {
        "/".to_owned()
    } else {
        removed
    }
}

/// Build the operation for one route + method + URI.
fn operation_for(
    route: &DocumentedRoute,
    method: &str,
    uri: &str,
    operations: &HashMap<String, Operation>,
    used_operation_ids: &mut HashMap<String, usize>,
) -> Operation {
    let mut operation = operations.get(&route.handler).cloned().unwrap_or_default();

    // Path parameters come from the URI; registered metadata may override
    // one (for example to give it a description or a non-string schema).
    for name in path_params(uri) {
        if !operation
            .parameters
            .iter()
            .any(|p| p.name == name && p.location == "path")
        {
            operation.parameters.push(Parameter::path(&name));
        }
    }
    operation.parameters.sort_by(|a, b| {
        (a.location.as_str(), a.name.as_str()).cmp(&(b.location.as_str(), b.name.as_str()))
    });

    if operation.responses.is_empty() {
        operation.responses.insert(
            "200".to_owned(),
            crate::document::Response {
                description: "OK".to_owned(),
                content: None,
            },
        );
    }

    if operation.operation_id.is_none() {
        operation.operation_id = Some(default_operation_id(method, uri));
    }
  disambiguate_operation_id(&mut operation, used_operation_ids);

    operation
}

/// Default `operationId` from HTTP method and URI slug (no handler module path).
fn default_operation_id(method: &str, uri: &str) -> String {
    let mut slug = method.to_owned();
    for segment in uri.split('/').filter(|segment| !segment.is_empty()) {
        slug.push('_');
        if let Some(name) = segment
            .strip_prefix('{')
            .and_then(|rest| rest.strip_suffix('}'))
        {
            slug.push_str(name.trim_end_matches('?'));
        } else {
            slug.push_str(segment);
        }
    }
    slug
}

/// Ensure every operation id in the document is unique (handles duplicates from
/// custom metadata as well as auto-generated ids).
fn disambiguate_operation_id(operation: &mut Operation, used_operation_ids: &mut HashMap<String, usize>) {
    let Some(id) = operation.operation_id.as_ref() else {
        return;
    };
    let count = used_operation_ids.entry(id.clone()).or_insert(0);
    *count += 1;
    if *count > 1 {
        operation.operation_id = Some(format!("{id}__{count}"));
    }
}

/// The `{name}` parameters of a URI, in order.
fn path_params(uri: &str) -> Vec<String> {
    uri.split('/')
        .filter_map(|segment| {
            segment
                .strip_prefix('{')
                .and_then(|rest| rest.strip_suffix('}'))
                .map(|name| name.trim_end_matches('?').to_owned())
        })
        .collect()
}

/// Collect every tag operations use into the document's `tags` block.
fn collect_tags(document: &mut OpenApi) {
    let mut names: Vec<String> = document
        .paths
        .values()
        .flat_map(|item| {
            [
                &item.get,
                &item.put,
                &item.post,
                &item.delete,
                &item.options,
                &item.patch,
            ]
        })
        .flatten()
        .flat_map(|operation| operation.tags.iter().cloned())
        .collect();
    names.sort();
    names.dedup();
    document.tags = names
        .into_iter()
        .map(|name| crate::document::Tag {
            name,
            description: String::new(),
        })
        .collect();
}

/// Normalize a finished document:
///
/// * hoist every `$defs` object (from `schemars` schemas) into
///   `components.schemas`,
/// * rewrite `#/$defs/Name` references to `#/components/schemas/Name`,
/// * drop stray `$schema` markers.
pub fn normalize(document: &mut OpenApi) -> OpenApi {
    let Ok(mut value) = serde_json::to_value(&*document) else {
        // Serialization of a struct we just built cannot fail in practice;
        // if it ever did, return the document unchanged.
        return document.clone();
    };
    let mut defs: BTreeMap<String, Value> = BTreeMap::new();
    collect_defs(&mut value, &mut defs);
    rewrite_refs(&mut value);
    if !defs.is_empty() {
        let components = value
            .as_object_mut()
            .expect("a document serializes to an object")
            .entry("components")
            .or_insert_with(|| serde_json::json!({}));
        let schemas = components
            .as_object_mut()
            .expect("components serializes to an object")
            .entry("schemas")
            .or_insert_with(|| serde_json::json!({}));
        let schemas = schemas.as_object_mut().expect("schemas is an object");
        for (name, schema) in defs {
            schemas.entry(name).or_insert(schema);
        }
    }
    // If the rewritten value no longer parses as an OpenAPI document,
    // return the original document unchanged rather than a partial one.
    serde_json::from_value(value).unwrap_or_else(|_| document.clone())
}

/// Move every `$defs` object in `value` into `defs`, removing the key.
fn collect_defs(value: &mut Value, defs: &mut BTreeMap<String, Value>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Object(taken)) = map.remove("$defs") {
                for (name, schema) in taken {
                    defs.entry(name).or_insert(schema);
                }
            }
            for child in map.values_mut() {
                collect_defs(child, defs);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_defs(child, defs);
            }
        }
        _ => {}
    }
}

/// Rewrite `#/$defs/Name` references to `#/components/schemas/Name`.
fn rewrite_refs(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("$schema");
            for (key, child) in map.iter_mut() {
                let mut rewritten = false;
                if key == "$ref" {
                    if let Value::String(reference) = &*child {
                        if let Some(name) = reference.strip_prefix("#/$defs/") {
                            *child = Value::String(format!("#/components/schemas/{name}"));
                            rewritten = true;
                        }
                    }
                }
                if !rewritten {
                    rewrite_refs(child);
                }
            }
        }
        Value::Array(items) => {
            for child in items {
                rewrite_refs(child);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(methods: &[&str], uri: &str, handler: &str) -> DocumentedRoute {
        DocumentedRoute {
            methods: methods.iter().map(|m| m.to_string()).collect(),
            uri: uri.to_owned(),
            handler: handler.to_owned(),
        }
    }

    fn config() -> ScrambleConfig {
        ScrambleConfig {
            title: "Test API".to_owned(),
            version: "2.0.0".to_owned(),
            description: String::new(),
            servers: String::new(),
            output_path: "openapi.json".to_owned(),
            exclude_paths: "/docs,/docs/*,/up".to_owned(),
            bearer_auth: false,
            ui_title: "Test API".to_owned(),
        }
    }

    #[test]
    fn get_route_becomes_a_path_with_a_path_parameter() {
        let routes = [route(&["GET", "HEAD"], "/api/users/{id}", "users::show")];
        let document = generate(&routes, &HashMap::new(), &config());

        let item = &document.paths["/api/users/{id}"];
        let operation = item.get.as_ref().unwrap();
        assert_eq!(operation.operation_id.as_deref(), Some("get_api_users_id"));
        assert_eq!(operation.parameters.len(), 1);
        assert_eq!(operation.parameters[0].name, "id");
        assert_eq!(operation.parameters[0].location, "path");
        assert!(operation.parameters[0].required);
        assert!(operation.responses.contains_key("200"));
        assert!(item.post.is_none());
    }

    #[test]
    fn optional_path_parameters_expand_into_two_paths() {
        let routes = [route(&["GET"], "/api/users/{id?}", "users::show")];
        let document = generate(&routes, &HashMap::new(), &config());

        assert!(document.paths.contains_key("/api/users"));
        assert!(document.paths.contains_key("/api/users/{id}"));
        assert!(document.paths["/api/users"]
            .get
            .as_ref()
            .unwrap()
            .parameters
            .is_empty());
    }

    #[test]
    fn excluded_paths_are_skipped() {
        let routes = [
            route(&["GET"], "/up", "health"),
            route(&["GET"], "/docs/api.json", "docs::json"),
            route(&["GET"], "/api/users", "users::index"),
        ];
        let document = generate(&routes, &HashMap::new(), &config());

        assert_eq!(document.paths.len(), 1);
        assert!(document.paths.contains_key("/api/users"));
    }

    #[test]
    fn registered_metadata_merges_over_route_defaults() {
        let routes = [route(&["POST"], "/api/users", "users::store")];
        let mut operations = HashMap::new();
        operations.insert(
            "users::store".to_owned(),
            Operation::new()
                .summary("Create a user")
                .tag("users")
                .response(201, "Created"),
        );
        let document = generate(&routes, &operations, &config());

        let operation = document.paths["/api/users"].post.as_ref().unwrap();
        assert_eq!(operation.summary.as_deref(), Some("Create a user"));
        assert_eq!(operation.tags, vec!["users"]);
        assert!(operation.responses.contains_key("201"));
        assert!(!operation.responses.contains_key("200"));
        assert_eq!(document.tags.len(), 1);
        assert_eq!(document.tags[0].name, "users");
    }

    #[test]
    fn bearer_auth_adds_the_scheme_and_a_global_requirement() {
        let routes = [route(&["GET"], "/api/users", "users::index")];
        let mut config = config();
        config.bearer_auth = true;
        let document = generate(&routes, &HashMap::new(), &config);

        let components = document.components.as_ref().unwrap();
        assert!(components.security_schemes.contains_key("bearerAuth"));
        assert_eq!(document.security.len(), 1);
    }
}
