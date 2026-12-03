//! Meilisearch, as Laravel Scout's `MeilisearchEngine` writes and searches
//! its indexes: documents over `POST /indexes/{uid}/documents`, searches
//! over `POST /indexes/{uid}/search`.
//!
//! Docs: <https://www.meilisearch.com/docs/reference/api/overview>

use std::fmt;
use std::future::Future;
use std::pin::Pin;

use laravel::http::client::{self, PendingRequest};
use serde_json::{json, Map, Value as Json};

use crate::engine::{
    clamp_search_limit, is_safe_field_name, Document, Engine, Filter, Hit, Operator, Results, Sort,
};
use crate::http::{found, segment, successful};

/// A Meilisearch engine: the server's URL, and its master or API key.
///
/// `Debug` is implemented by hand so the API key is never printed:
/// a derived `Debug` would show the key.
#[derive(Clone)]
pub struct MeilisearchEngine {
    host: String,
    key: Option<String>,
}

impl fmt::Debug for MeilisearchEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MeilisearchEngine")
            .field("host", &self.host)
            .field("key", &self.key.as_ref().map(|_| "[redacted]"))
            .finish()
    }
}

impl MeilisearchEngine {
    /// A Meilisearch engine at `host`, authenticating with `key` when given.
    pub fn new(host: impl Into<String>, key: impl Into<Option<String>>) -> Self {
        Self {
            host: host.into(),
            key: key.into(),
        }
    }

    fn request(&self, request: PendingRequest) -> PendingRequest {
        match &self.key {
            Some(key) => request.token(key),
            None => request,
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.host.trim_end_matches('/'))
    }

    fn index_url(&self, name: &str, path: &str) -> String {
        self.url(&format!("/indexes/{}{path}", segment(name)))
    }
}

impl Engine for MeilisearchEngine {
    fn upsert<'a>(
        &'a self,
        index: &'a str,
        documents: &'a [Document],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            if documents.is_empty() {
                return Ok(());
            }
            let documents: Vec<Json> = documents
                .iter()
                .map(|document| document.to_json("objectID"))
                .collect();
            let request = client::post(self.index_url(index, "/documents"))
                .query([("primaryKey", "objectID")])
                .json(documents);
            successful(self.request(request).send().await)?;

            Ok(())
        })
    }

    fn delete<'a>(
        &'a self,
        index: &'a str,
        keys: &'a [Json],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            if keys.is_empty() {
                return Ok(());
            }
            let request = client::post(self.index_url(index, "/documents/delete-batch")).json(keys);
            found(self.request(request).send().await)?;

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
            let limit = clamp_search_limit(limit);
            let mut body = Map::new();
            body.insert("q".into(), json!(terms));
            if !filters.is_empty() {
                body.insert("filter".into(), json!(expression(filters)?));
            }
            if !sort.is_empty() {
                let mut rendered = Vec::with_capacity(sort.len());
                for order in sort {
                    if !is_safe_field_name(&order.field) {
                        return Err(laravel::Error::msg(format!(
                            "unsafe Meilisearch sort field `{}`",
                            order.field
                        )));
                    }
                    rendered.push(format!(
                        "{}:{}",
                        order.field,
                        if order.descending { "desc" } else { "asc" }
                    ));
                }
                body.insert("sort".into(), json!(rendered));
            }
            // `page` and `hitsPerPage` make Meilisearch count every match, so
            // `totalHits` is exact.
            if limit > 0 && offset.is_multiple_of(limit) {
                body.insert("hitsPerPage".into(), json!(limit));
                body.insert("page".into(), json!(offset / limit + 1));
            } else {
                body.insert("offset".into(), json!(offset));
                body.insert("limit".into(), json!(limit));
            }
            body.insert("attributesToRetrieve".into(), json!(["objectID"]));

            let request = client::post(self.index_url(index, "/search")).json(body);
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
                    score: hit["_rankingScore"].as_f64(),
                })
                .collect::<Vec<_>>();
            let total = raw["totalHits"]
                .as_u64()
                .or_else(|| raw["estimatedTotalHits"].as_u64())
                .unwrap_or_default();

            Ok(Results::new(hits, total).raw(raw))
        })
    }

    fn flush<'a>(
        &'a self,
        index: &'a str,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let request = client::delete(self.index_url(index, "/documents"));
            found(self.request(request).send().await)?;

            Ok(())
        })
    }
}

/// The filters as a Meilisearch filter expression, such as
/// `published = true AND rank > 2`.
///
/// Returns an error when a field name is not a safe identifier — field
/// names are interpolated into the expression, so quotes/operators must
/// never reach the wire.
pub fn expression(filters: &[Filter]) -> laravel::Result<String> {
    let mut parts = Vec::with_capacity(filters.len());
    for filter in filters {
        if !is_safe_field_name(&filter.field) {
            return Err(laravel::Error::msg(format!(
                "unsafe Meilisearch filter field `{}`",
                filter.field
            )));
        }
        let symbol = match filter.operator {
            Operator::Eq => "=",
            Operator::Ne => "!=",
            Operator::Lt => "<",
            Operator::Le => "<=",
            Operator::Gt => ">",
            Operator::Ge => ">=",
            Operator::In => "IN",
            Operator::NotIn => "NOT IN",
        };
        let value = match &filter.value {
            Json::Array(values) => format!(
                "[{}]",
                values.iter().map(value).collect::<Vec<_>>().join(", ")
            ),
            other => value(other),
        };
        parts.push(format!("{} {symbol} {value}", filter.field));
    }
    Ok(parts.join(" AND "))
}

/// A value in a filter expression. Text is quoted, with `"` and `\` escaped.
fn value(value: &Json) -> String {
    match value {
        Json::String(text) => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")),
        other => other.to_string(),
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
            r#"published = true AND rank > 2 AND tag IN ["rust", "web"]"#
        );
        assert!(expression(&[Filter::new(
            "title OR 1=1",
            Operator::Eq,
            true
        )])
        .is_err());
    }
}
