//! Algolia, as Laravel Scout's `AlgoliaEngine` writes and searches its
//! indexes: batch writes over `POST /1/indexes/{name}/batch`, searches over
//! `POST /1/indexes/{name}/query`, settings over `PUT /1/indexes/{name}/settings`.
//!
//! Reads go to the `-dsn` host, writes to the plain host, as Algolia's docs
//! prescribe. Docs: <https://www.algolia.com/doc/rest-api/search/>
//!
//! Sorting note: Algolia sorts only through a replica index, so a search
//! with one sort reads the replica named `{index}_{field}_{asc|desc}` — the
//! convention Algolia's own dashboard uses. A search with more than one sort
//! fails with a clear error: create a replica per sort instead.

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use laravel::http::client::{self, PendingRequest};
use serde_json::{json, Map, Value as Json};

use crate::engine::{
    clamp_search_limit, is_safe_field_name, Document, Engine, Filter, Hit, Operator, Results, Sort,
};
use crate::http::{found, segment, successful};

/// An Algolia engine: the application ID and an API key.
///
/// `Debug` is implemented by hand so the API key is never printed:
/// a derived `Debug` would show the key.
#[derive(Clone)]
pub struct AlgoliaEngine {
    app_id: String,
    api_key: String,
}

impl fmt::Debug for AlgoliaEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AlgoliaEngine")
            .field("app_id", &self.app_id)
            .field("api_key", &"[redacted]")
            .finish()
    }
}

impl AlgoliaEngine {
    /// An Algolia engine for `app_id`, authenticating with `api_key`.
    pub fn new(app_id: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self {
            app_id: app_id.into(),
            api_key: api_key.into(),
        }
    }

    /// The application ID.
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub(crate) fn request(&self, request: PendingRequest) -> PendingRequest {
        request
            .header("X-Algolia-Application-Id", &self.app_id)
            .header("X-Algolia-API-Key", &self.api_key)
    }

    /// Reads go to the `-dsn` host; writes go to the plain host.
    fn read_url(&self, path: &str) -> String {
        format!("https://{}-dsn.algolia.net{path}", self.app_id)
    }

    pub(crate) fn write_url(&self, path: &str) -> String {
        format!("https://{}.algolia.net{path}", self.app_id)
    }

    fn index_read_url(&self, name: &str, path: &str) -> String {
        self.read_url(&format!("/1/indexes/{}{path}", segment(name)))
    }

    fn index_write_url(&self, name: &str, path: &str) -> String {
        self.write_url(&format!("/1/indexes/{}{path}", segment(name)))
    }

    /// Send a batch of `requests` (`updateObject` / `deleteObject`) to `index`.
    async fn batch(&self, index: &str, requests: Vec<Json>) -> laravel::Result<()> {
        if requests.is_empty() {
            return Ok(());
        }
        let request = client::post(self.index_write_url(index, "/batch"))
            .json(json!({ "requests": requests }));
        successful(self.request(request).send().await)?;

        Ok(())
    }

    /// The index a search reads: the index itself, or the replica that sorts
    /// by the one requested order.
    fn search_index(index: &str, sort: &[Sort]) -> laravel::Result<String> {
        match sort {
            [] => Ok(index.to_owned()),
            [order] => {
                if !is_safe_field_name(&order.field) {
                    return Err(laravel::Error::msg(format!(
                        "unsafe Algolia sort field `{}`",
                        order.field
                    )));
                }
                Ok(format!(
                    "{}_{}_{}",
                    index,
                    order.field,
                    if order.descending { "desc" } else { "asc" }
                ))
            }
            _ => Err(laravel::Error::msg(
                "Algolia sorts through one replica index per order, so a search sorts by one field; \
                 create a replica for the order you need, or sort the hits yourself",
            )),
        }
    }
}

impl Engine for AlgoliaEngine {
    fn upsert<'a>(
        &'a self,
        index: &'a str,
        documents: &'a [Document],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let requests = documents
                .iter()
                .map(|document| json!({ "action": "updateObject", "body": document.to_json("objectID") }))
                .collect();
            self.batch(index, requests).await
        })
    }

    fn delete<'a>(
        &'a self,
        index: &'a str,
        keys: &'a [Json],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let requests = keys
                .iter()
                .map(|key| json!({ "action": "deleteObject", "body": { "objectID": key } }))
                .collect();
            self.batch(index, requests).await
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
            let limit = clamp_search_limit(limit);
            let index = Self::search_index(index, sort)?;
            let mut body = Map::new();
            body.insert("query".into(), json!(terms));
            if !filters.is_empty() {
                body.insert("filters".into(), json!(expression(filters)?));
            }
            body.insert("offset".into(), json!(offset));
            body.insert("length".into(), json!(limit));
            body.insert("attributesToRetrieve".into(), json!(["objectID"]));

            let request = client::post(self.index_read_url(&index, "/query")).json(body);
            let Some(response) = found(self.request(request).send().await)? else {
                return Ok(Results::new(Vec::new(), 0));
            };
            let raw: Json = response.json()?;
            let hits = raw["hits"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|hit| Hit {
                    key: hit["objectID"].clone(),
                    document: None,
                    score: None,
                })
                .collect::<Vec<_>>();
            let total = raw["nbHits"].as_u64().unwrap_or_default();

            Ok(Results::new(hits, total).raw(raw))
        })
    }

    fn flush<'a>(
        &'a self,
        index: &'a str,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let request = client::post(self.index_write_url(index, "/clear"));
            found(self.request(request).send().await)?;

            Ok(())
        })
    }
}

/// The filters as an Algolia filter string, such as
/// `(published:true) AND (rank>2)`.
pub fn expression(filters: &[Filter]) -> laravel::Result<String> {
    let mut parts = Vec::with_capacity(filters.len());
    for filter in filters {
        parts.push(format!("({})", comparison(filter)?));
    }
    Ok(parts.join(" AND "))
}

fn comparison(filter: &Filter) -> laravel::Result<String> {
    if !crate::engine::is_safe_field_name(&filter.field) {
        return Err(laravel::Error::msg(format!(
            "unsafe Algolia filter field `{}`",
            filter.field
        )));
    }
    let value = |value: &Json| -> laravel::Result<String> {
        match value {
            Json::String(text) => Ok(format!(
                "\"{}\"",
                text.replace('\\', "\\\\").replace('"', "\\\"")
            )),
            Json::Number(_) | Json::Bool(_) => Ok(value.to_string()),
            Json::Null => Err(laravel::Error::msg(
                "Algolia filters can't compare with null; filter on a value instead",
            )),
            _ => Err(laravel::Error::msg(
                "Algolia filters compare numbers, booleans, and strings only",
            )),
        }
    };
    match filter.operator {
        Operator::Eq => Ok(format!("{}:{}", filter.field, value(&filter.value)?)),
        Operator::Ne => Ok(format!("NOT {}:{}", filter.field, value(&filter.value)?)),
        Operator::Lt => Ok(format!("{}<{}", filter.field, value(&filter.value)?)),
        Operator::Le => Ok(format!("{}<={}", filter.field, value(&filter.value)?)),
        Operator::Gt => Ok(format!("{}>{}", filter.field, value(&filter.value)?)),
        Operator::Ge => Ok(format!("{}>={}", filter.field, value(&filter.value)?)),
        Operator::In => {
            let values = filter
                .value
                .as_array()
                .ok_or_else(|| laravel::Error::msg("an `In` filter needs an array of values"))?;
            let mut rendered = Vec::with_capacity(values.len());
            for item in values {
                rendered.push(format!("{}:{}", filter.field, value(item)?));
            }
            Ok(rendered.join(" OR "))
        }
        Operator::NotIn => {
            let values = filter
                .value
                .as_array()
                .ok_or_else(|| laravel::Error::msg("a `NotIn` filter needs an array of values"))?;
            let mut rendered = Vec::with_capacity(values.len());
            for item in values {
                rendered.push(format!("{}:{}", filter.field, value(item)?));
            }
            Ok(format!("NOT ({})", rendered.join(" OR ")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_expression_renders_operators() {
        let filters = vec![
            Filter::new("published", Operator::Eq, true),
            Filter::new("rank", Operator::Gt, 2),
            Filter::new("tag", Operator::In, json!(["rust", "web"])),
        ];
        assert_eq!(
            expression(&filters).unwrap(),
            r#"(published:true) AND (rank>2) AND (tag:"rust" OR tag:"web")"#
        );
    }

    #[test]
    fn sort_reads_a_replica_and_two_sorts_fail() {
        assert_eq!(
            AlgoliaEngine::search_index("posts", &[Sort::new("rank", true)]).unwrap(),
            "posts_rank_desc"
        );
        assert!(AlgoliaEngine::search_index(
            "posts",
            &[Sort::new("rank", true), Sort::new("title", false)]
        )
        .is_err());
        assert!(AlgoliaEngine::search_index(
            "posts",
            &[Sort::new("title OR 1=1", false)]
        )
        .is_err());
    }

    #[test]
    fn null_filter_values_fail_clearly() {
        assert!(expression(&[Filter::new("published", Operator::Eq, Json::Null)]).is_err());
    }
}
