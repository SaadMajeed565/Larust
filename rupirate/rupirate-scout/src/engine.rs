//! The standalone engine contract and query builder.
//!
//! An [`Engine`] stores documents per index and answers searches with their
//! keys. It never sees a model: [`Scout`](crate::Scout) turns a
//! [`Searchable`](crate::Searchable) into a [`Document`] and hands it to the
//! engine, and the engine hands back [`Hit`]s.

use std::future::Future;
use std::pin::Pin;

use serde_json::{Map, Value as Json};

/// A record as an index stores it: the key, and each indexed field's value.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// The record's key, such as `5` or a UUID's text.
    pub key: Json,
    /// The indexed fields' values, by name.
    pub fields: Map<String, Json>,
}

impl Document {
    /// A document from its key and fields.
    pub fn new(key: impl Into<Json>, fields: Map<String, Json>) -> Self {
        Self {
            key: key.into(),
            fields,
        }
    }

    /// The document as one JSON object, with the key stored under `key_field`
    /// (Algolia wants `objectID`, Typesense wants `id`).
    pub fn to_json(&self, key_field: &str) -> Json {
        let mut object = self.fields.clone();
        object.insert(key_field.to_owned(), self.key.clone());
        Json::Object(object)
    }

    /// The document's text fields joined, for scoring and embedding.
    pub fn text(&self) -> String {
        self.fields
            .values()
            .filter_map(|value| match value {
                Json::String(text) if !text.trim().is_empty() => Some(text.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// The operator of a [`Filter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
    /// `=`
    Eq,
    /// `!=`
    Ne,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// The field equals one of the values.
    In,
    /// The field equals none of the values.
    NotIn,
}

/// A search's filter on one field. A search keeps the documents that pass
/// every one of its filters.
#[derive(Debug, Clone, PartialEq)]
pub struct Filter {
    /// The field's name.
    pub field: String,
    /// How the field compares with the value.
    pub operator: Operator,
    /// The value, or the array of values for `In` and `NotIn`.
    pub value: Json,
}

impl Filter {
    /// A filter on `field` with `operator` against `value`.
    ///
    /// `field` must be a safe identifier (see [`is_safe_field_name`]);
    /// unsafe names are rejected when the engine builds a filter string.
    pub fn new(field: impl Into<String>, operator: Operator, value: impl Into<Json>) -> Self {
        Self {
            field: field.into(),
            operator,
            value: value.into(),
        }
    }
}

/// Hard cap on a search window so a typo cannot pull unbounded hits.
pub const MAX_SEARCH_LIMIT: u64 = 1_000;

/// Clamp `limit` to a safe page size for every engine, including direct
/// [`Engine::search`] calls that bypass [`Query::take`].
pub fn clamp_search_limit(limit: u64) -> u64 {
    limit.clamp(1, MAX_SEARCH_LIMIT)
}

/// Whether `name` is safe to interpolate into a Meilisearch / Algolia /
/// Typesense filter or sort expression. Letters, digits, `_`, and `.`
/// (nested attributes) only — spaces, quotes, and operators are rejected.
pub fn is_safe_field_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    name.len() <= 128
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
        && !name.contains("..")
        && !name.ends_with('.')
}

/// A search's order by a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sort {
    /// The field's name.
    pub field: String,
    /// Whether the largest values come first.
    pub descending: bool,
}

impl Sort {
    /// Order by `field`, largest first when `descending`.
    pub fn new(field: impl Into<String>, descending: bool) -> Self {
        Self {
            field: field.into(),
            descending,
        }
    }
}

/// One match: the key of a document, its relevance, and the document itself
/// when the engine returns it.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    /// The matching document's key.
    pub key: Json,
    /// The document, when the engine returns full documents (the collection
    /// engine does; remote engines return only keys by default).
    pub document: Option<Json>,
    /// The engine's relevance score, when it reports one.
    pub score: Option<f64>,
}

/// What a search found: the hits in the engine's order, and how many
/// documents match in all.
#[derive(Debug, Clone, PartialEq)]
pub struct Results {
    /// The hits of this window, in the engine's order.
    pub hits: Vec<Hit>,
    /// How many documents match in all, of which `hits` is one window.
    pub total: u64,
    /// The engine's raw response, when it has one.
    pub raw: Json,
}

impl Results {
    /// Results with `hits` and `total`, and no raw response.
    pub fn new(hits: Vec<Hit>, total: u64) -> Self {
        Self {
            hits,
            total,
            raw: Json::Null,
        }
    }

    /// The same results with the engine's raw response attached.
    pub fn raw(mut self, raw: Json) -> Self {
        self.raw = raw;
        self
    }

    /// The hits' keys, in order.
    pub fn keys(&self) -> Vec<Json> {
        self.hits.iter().map(|hit| hit.key.clone()).collect()
    }
}

/// A search engine: it stores each index's documents and answers searches
/// with their keys.
///
/// Methods return boxed futures so the trait stays object-safe: a `Scout`
/// holds any engine behind `Arc<dyn Engine>`, including engines apps write
/// themselves.
pub trait Engine: Send + Sync {
    /// Add `documents` to `index`, replacing the documents with the same keys.
    fn upsert<'a>(
        &'a self,
        index: &'a str,
        documents: &'a [Document],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>>;

    /// Remove the documents with `keys` from `index`. Keys the index doesn't
    /// hold, and an index that doesn't exist, aren't errors.
    fn delete<'a>(
        &'a self,
        index: &'a str,
        keys: &'a [Json],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>>;

    /// Return the documents that match `terms` under `filters` and `sort`,
    /// one window of `limit` results after `offset`.
    fn search<'a>(
        &'a self,
        index: &'a str,
        terms: &'a str,
        filters: &'a [Filter],
        sort: &'a [Sort],
        offset: u64,
        limit: u64,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<Results>> + Send + 'a>>;

    /// Remove every document from `index`. A missing index isn't an error.
    fn flush<'a>(
        &'a self,
        index: &'a str,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>>;
}

/// A search in progress: terms, filters, orders, and a window, built
/// fluently and run with [`get`](Query::get).
pub struct Query<'a> {
    engine: &'a dyn Engine,
    index: String,
    terms: String,
    filters: Vec<Filter>,
    sort: Vec<Sort>,
    offset: u64,
    limit: u64,
}

impl<'a> Query<'a> {
    /// Start a search of `index` for `terms` on `engine`. Blank terms match
    /// every document.
    pub fn new(engine: &'a dyn Engine, index: impl Into<String>, terms: impl Into<String>) -> Self {
        Self {
            engine,
            index: index.into(),
            terms: terms.into(),
            filters: Vec::new(),
            sort: Vec::new(),
            offset: 0,
            limit: 1000,
        }
    }

    /// Keep only the documents where `field` compares with `value`.
    pub fn filter(
        mut self,
        field: impl Into<String>,
        operator: Operator,
        value: impl Into<Json>,
    ) -> Self {
        self.filters.push(Filter::new(field, operator, value));
        self
    }

    /// Order by `field`, largest first when `descending`.
    pub fn order_by(mut self, field: impl Into<String>, descending: bool) -> Self {
        self.sort.push(Sort::new(field, descending));
        self
    }

    /// Skip the first `offset` matches.
    pub fn offset(mut self, offset: u64) -> Self {
        self.offset = offset;
        self
    }

    /// Return at most `limit` matches (clamped to [`MAX_SEARCH_LIMIT`]).
    pub fn take(mut self, limit: u64) -> Self {
        self.limit = clamp_search_limit(limit);
        self
    }

    /// Run the search.
    pub async fn get(self) -> laravel::Result<Results> {
        for filter in &self.filters {
            if !is_safe_field_name(&filter.field) {
                return Err(laravel::Error::msg(format!(
                    "unsafe scout filter field `{}`",
                    filter.field
                )));
            }
        }
        for sort in &self.sort {
            if !is_safe_field_name(&sort.field) {
                return Err(laravel::Error::msg(format!(
                    "unsafe scout sort field `{}`",
                    sort.field
                )));
            }
        }
        self.engine
            .search(
                &self.index,
                &self.terms,
                &self.filters,
                &self.sort,
                self.offset,
                clamp_search_limit(self.limit),
            )
            .await
    }

    /// Run the search and return only the matching keys, in order.
    pub async fn keys(self) -> laravel::Result<Vec<Json>> {
        Ok(self.get().await?.keys())
    }
}

/// Whether `document` passes every filter. Shared by the engines that
/// filter client-side.
pub fn passes(document: &Document, filters: &[Filter]) -> bool {
    filters.iter().all(|filter| {
        let value = document.fields.get(&filter.field);
        match filter.operator {
            Operator::Eq => matches_value(value, &filter.value, true),
            Operator::Ne => matches_value(value, &filter.value, false),
            Operator::Lt => compare(value, &filter.value, |ordering| ordering.is_lt()),
            Operator::Le => compare(value, &filter.value, |ordering| ordering.is_le()),
            Operator::Gt => compare(value, &filter.value, |ordering| ordering.is_gt()),
            Operator::Ge => compare(value, &filter.value, |ordering| ordering.is_ge()),
            Operator::In => filter.value.as_array().is_some_and(|values| {
                values
                    .iter()
                    .any(|wanted| matches_value(value, wanted, true))
            }),
            Operator::NotIn => filter.value.as_array().is_some_and(|values| {
                values
                    .iter()
                    .all(|wanted| matches_value(value, wanted, false))
            }),
        }
    })
}

fn matches_value(actual: Option<&Json>, wanted: &Json, equal: bool) -> bool {
    // A document field holds its key under the key field name only when the
    // caller put it there; a missing field equals only `null`.
    let same = match (actual, wanted) {
        (None, Json::Null) => true,
        (None, _) => false,
        (Some(actual), wanted) => actual == wanted,
    };
    same == equal
}

fn compare(
    actual: Option<&Json>,
    wanted: &Json,
    check: impl Fn(std::cmp::Ordering) -> bool,
) -> bool {
    let Some(actual) = actual else { return false };
    match (actual.as_f64(), wanted.as_f64()) {
        (Some(left), Some(right)) => left.partial_cmp(&right).is_some_and(check),
        _ => match (actual.as_str(), wanted.as_str()) {
            (Some(left), Some(right)) => check(left.cmp(right)),
            _ => false,
        },
    }
}

/// Split text into lowercase search terms.
pub fn tokenize(text: &str) -> Vec<String> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn doc(key: i64, title: &str, published: bool) -> Document {
        Document::new(
            key,
            serde_json::from_value(json!({ "title": title, "published": published })).unwrap(),
        )
    }

    #[test]
    fn filters_match_values() {
        let document = doc(1, "Rust tips", true);
        assert!(passes(
            &document,
            &[Filter::new("published", Operator::Eq, true)]
        ));
        assert!(!passes(
            &document,
            &[Filter::new("published", Operator::Eq, false)]
        ));
        assert!(passes(
            &document,
            &[Filter::new("title", Operator::Ne, "Go")]
        ));
        assert!(passes(
            &document,
            &[Filter::new(
                "title",
                Operator::In,
                json!(["Rust tips", "Other"])
            )]
        ));
        assert!(!passes(
            &document,
            &[Filter::new("title", Operator::NotIn, json!(["Rust tips"]))]
        ));
        assert!(!passes(
            &document,
            &[Filter::new("missing", Operator::Eq, 1)]
        ));
        assert!(passes(
            &document,
            &[Filter::new("missing", Operator::Eq, Json::Null)]
        ));
    }

    #[test]
    fn tokenize_splits_and_lowercases() {
        assert_eq!(
            tokenize("Rust for Web-Developers!"),
            ["rust", "for", "web", "developers"]
        );
    }

    #[test]
    fn document_to_json_stores_key_under_the_named_field() {
        let document = doc(7, "Hello", true);
        assert_eq!(document.to_json("objectID")["objectID"], 7);
        assert_eq!(document.to_json("id")["id"], 7);
    }

    #[test]
    fn clamp_search_limit_bounds_page_size() {
        assert_eq!(clamp_search_limit(0), 1);
        assert_eq!(clamp_search_limit(50), 50);
        assert_eq!(clamp_search_limit(MAX_SEARCH_LIMIT), MAX_SEARCH_LIMIT);
        assert_eq!(clamp_search_limit(u64::MAX), MAX_SEARCH_LIMIT);
    }

    #[test]
    fn field_names_reject_filter_injection() {
        assert!(is_safe_field_name("published"));
        assert!(is_safe_field_name("meta.rank"));
        assert!(!is_safe_field_name(""));
        assert!(!is_safe_field_name("1bad"));
        assert!(!is_safe_field_name("title OR 1=1"));
        assert!(!is_safe_field_name("title\""));
        assert!(!is_safe_field_name("a..b"));
        assert!(!is_safe_field_name("trailing."));
    }
}
