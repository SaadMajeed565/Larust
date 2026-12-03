//! Typesense, as Laravel Scout's `TypesenseEngine` writes and searches its
//! collections: JSONL imports over `POST /collections/{name}/documents/import`,
//! searches over `POST /collections/{name}/documents/search`.
//!
//! Docs: <https://typesense.org/docs/26.0/api/search.html>
//!
//! Typesense searches a `query_by` list of text fields. This engine learns
//! those fields from the documents it indexes (the string fields it has
//! seen for the collection), so index before searching, or set them with
//! [`TypesenseEngine::with_query_by`].

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::RwLock;

use laravel::http::client::{self, PendingRequest};
use serde_json::{json, Map, Value as Json};

use crate::engine::{
    clamp_search_limit, Document, Engine, Filter, Hit, Operator, Results, Sort,
};
use crate::http::{found, segment, successful};

/// A Typesense engine: the server's host, port, protocol, and API key.
pub struct TypesenseEngine {
    host: String,
    port: u16,
    protocol: String,
    api_key: String,
    /// The text fields to search, per collection, as learned from indexed
    /// documents or set explicitly.
    query_by: RwLock<HashMap<String, Vec<String>>>,
}

impl fmt::Debug for TypesenseEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypesenseEngine")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("protocol", &self.protocol)
            .field("api_key", &"[redacted]")
            .finish_non_exhaustive()
    }
}

impl TypesenseEngine {
    /// A Typesense engine at `protocol://host:port`, authenticating with
    /// `api_key`.
    pub fn new(
        host: impl Into<String>,
        port: u16,
        protocol: impl Into<String>,
        api_key: impl Into<String>,
    ) -> Self {
        Self {
            host: host.into(),
            port,
            protocol: protocol.into(),
            api_key: api_key.into(),
            query_by: RwLock::new(HashMap::new()),
        }
    }

    /// Search these fields for `index`, instead of learning them from
    /// indexed documents.
    pub fn with_query_by(self, index: impl Into<String>, fields: Vec<String>) -> Self {
        if let Ok(mut query_by) = self.query_by.write() {
            query_by.insert(index.into(), fields);
        }
        self
    }

    fn request(&self, request: PendingRequest) -> PendingRequest {
        request.header("X-TYPESENSE-API-KEY", &self.api_key)
    }

    fn url(&self, path: &str) -> String {
        format!("{}://{}:{}{path}", self.protocol, self.host, self.port)
    }

    fn collection_url(&self, name: &str, path: &str) -> String {
        self.url(&format!("/collections/{}{path}", segment(name)))
    }

    /// Remember the string fields of `documents` as the fields a search of
    /// `index` reads.
    fn learn_fields(&self, index: &str, documents: &[Document]) {
        let mut fields: Vec<String> = Vec::new();
        for document in documents {
            for (name, value) in &document.fields {
                if matches!(value, Json::String(_)) && !fields.contains(name) {
                    fields.push(name.clone());
                }
            }
        }
        if fields.is_empty() {
            return;
        }
        if let Ok(mut query_by) = self.query_by.write() {
            query_by.insert(index.to_owned(), fields);
        }
    }

    fn query_by(&self, index: &str) -> laravel::Result<Vec<String>> {
        self.query_by
            .read()
            .map_err(|_| laravel::Error::msg("the typesense engine's lock is poisoned"))?
            .get(index)
            .cloned()
            .ok_or_else(|| {
                laravel::Error::msg(format!(
                    "Typesense needs `query_by` fields to search `{index}`; index documents first, or set \
                     them with `TypesenseEngine::with_query_by`"
                ))
            })
    }
}

impl Engine for TypesenseEngine {
    fn upsert<'a>(
        &'a self,
        index: &'a str,
        documents: &'a [Document],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            if documents.is_empty() {
                return Ok(());
            }
            self.learn_fields(index, documents);
            let jsonl = documents
                .iter()
                .map(|document| document.to_json("id").to_string())
                .collect::<Vec<_>>()
                .join("\n");
            let request = client::post(self.collection_url(index, "/documents/import"))
                .query([("action", "upsert")])
                .body(jsonl, "text/plain");
            let response = successful(self.request(request).send().await)?;
            // One JSON result per line; any failure is an error.
            let body: String = response.text().into_owned();
            for line in body.lines() {
                let line: Json = serde_json::from_str(line).map_err(laravel::Error::from)?;
                if line["success"].as_bool() != Some(true) {
                    return Err(laravel::Error::msg(format!(
                        "Typesense didn't index a document in `{index}`: {line}"
                    )));
                }
            }

            Ok(())
        })
    }

    fn delete<'a>(
        &'a self,
        index: &'a str,
        keys: &'a [Json],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            for key in keys {
                let id = match key {
                    Json::String(text) => text.clone(),
                    other => other.to_string(),
                };
                let request = client::delete(
                    self.collection_url(index, &format!("/documents/{}", segment(&id))),
                );
                found(self.request(request).send().await)?;
            }
            Ok(())
        })
    }

    fn search<'a>(
        &'a self,
        index: &'a str,
        terms: &'a str,
        filters: &'a [Filter],
        sort: &'a [Sort],
        offset: u64,
        limit: u64,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<Results>> + Send + 'a>> {
        Box::pin(async move {
            let query_by = self.query_by(index)?.join(",");
            let limit = clamp_search_limit(limit);
            let page = offset / limit + 1;
            let per_page = limit + offset % limit;
            let mut body = Map::new();
            body.insert(
                "q".into(),
                json!(if terms.trim().is_empty() { "*" } else { terms }),
            );
            body.insert("query_by".into(), json!(query_by));
            if !filters.is_empty() {
                body.insert("filter_by".into(), json!(filter_by(filters)?));
            }
            if !sort.is_empty() {
                let mut sort_by = Vec::with_capacity(sort.len());
                for order in sort {
                    if !crate::engine::is_safe_field_name(&order.field) {
                        return Err(laravel::Error::msg(format!(
                            "unsafe Typesense sort field `{}`",
                            order.field
                        )));
                    }
                    sort_by.push(format!(
                        "{}:{}",
                        order.field,
                        if order.descending { "desc" } else { "asc" }
                    ));
                }
                body.insert("sort_by".into(), json!(sort_by.join(", ")));
            }
            body.insert("per_page".into(), json!(per_page));
            body.insert("page".into(), json!(page));

            let request = client::post(self.collection_url(index, "/documents/search")).json(body);
            let Some(response) = found(self.request(request).send().await)? else {
                return Ok(Results::new(Vec::new(), 0));
            };
            let raw: Json = response.json()?;
            let skip = (offset % limit) as usize;
            let hits = raw["hits"]
                .as_array()
                .into_iter()
                .flatten()
                .skip(skip)
                .map(|hit| Hit {
                    key: hit["document"]["id"].clone(),
                    document: None,
                    score: None,
                })
                .collect::<Vec<_>>();
            let total = raw["found"].as_u64().unwrap_or_default();

            Ok(Results::new(hits, total).raw(raw))
        })
    }

    fn flush<'a>(
        &'a self,
        index: &'a str,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            // Typesense has no clear-all endpoint, so read the ids in pages and
            // delete them, until a page comes back empty.
            for _ in 0..100 {
                let found = self.search(index, "", &[], &[], 0, 250).await?;
                if found.hits.is_empty() {
                    return Ok(());
                }
                let keys: Vec<Json> = found.hits.iter().map(|hit| hit.key.clone()).collect();
                self.delete(index, &keys).await?;
            }
            Err(laravel::Error::msg(format!(
                "Typesense didn't empty `{index}` after 100 pages of deletes"
            )))
        })
    }
}

/// The filters as a Typesense `filter_by` expression, such as
/// `published:true && rank:>2`.
pub fn filter_by(filters: &[Filter]) -> laravel::Result<String> {
    let mut parts = Vec::with_capacity(filters.len());
    for filter in filters {
        parts.push(comparison(filter)?);
    }
    Ok(parts.join(" && "))
}

fn comparison(filter: &Filter) -> laravel::Result<String> {
    if !crate::engine::is_safe_field_name(&filter.field) {
        return Err(laravel::Error::msg(format!(
            "unsafe Typesense filter field `{}`",
            filter.field
        )));
    }
    let value = |value: &Json| -> laravel::Result<String> {
        match value {
            Json::String(text) => Ok(format!("`{}`", text.replace('`', "\\`"))),
            Json::Number(_) | Json::Bool(_) => Ok(value.to_string()),
            Json::Null => Err(laravel::Error::msg(
                "Typesense filters can't compare with null; filter on a value instead",
            )),
            _ => Err(laravel::Error::msg(
                "Typesense filters compare numbers, booleans, and strings only",
            )),
        }
    };
    match filter.operator {
        Operator::Eq => Ok(format!("{}:{}", filter.field, value(&filter.value)?)),
        Operator::Ne => Ok(format!("{}:!={}", filter.field, value(&filter.value)?)),
        Operator::Lt => Ok(format!("{}:<{}", filter.field, value(&filter.value)?)),
        Operator::Le => Ok(format!("{}:<={}", filter.field, value(&filter.value)?)),
        Operator::Gt => Ok(format!("{}:>{}", filter.field, value(&filter.value)?)),
        Operator::Ge => Ok(format!("{}:>={}", filter.field, value(&filter.value)?)),
        Operator::In => {
            let values = filter
                .value
                .as_array()
                .ok_or_else(|| laravel::Error::msg("an `In` filter needs an array of values"))?;
            let mut rendered = Vec::with_capacity(values.len());
            for item in values {
                rendered.push(value(item)?);
            }
            Ok(format!("{}:[{}]", filter.field, rendered.join(", ")))
        }
        Operator::NotIn => {
            let values = filter
                .value
                .as_array()
                .ok_or_else(|| laravel::Error::msg("a `NotIn` filter needs an array of values"))?;
            let mut rendered = Vec::with_capacity(values.len());
            for item in values {
                rendered.push(value(item)?);
            }
            Ok(format!("{}:!=[{}]", filter.field, rendered.join(", ")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_by_renders_operators() {
        let filters = vec![
            Filter::new("published", Operator::Eq, true),
            Filter::new("rank", Operator::Gt, 2),
            Filter::new("tag", Operator::In, json!(["rust", "web"])),
        ];
        assert_eq!(
            filter_by(&filters).unwrap(),
            "published:true && rank:>2 && tag:[`rust`, `web`]"
        );
    }
}
