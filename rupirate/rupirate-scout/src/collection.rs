//! The collection engine: search over documents held in memory.
//!
//! The default engine. It needs no service, so it is the engine for tests
//! and for small data. It scores by term frequency across the document's
//! text fields, most matches first, then the newest key.

use std::collections::HashMap;
use std::sync::RwLock;

use std::future::Future;
use std::pin::Pin;

use serde_json::Value as Json;

use crate::engine::{
    clamp_search_limit, passes, tokenize, Document, Engine, Filter, Hit, Results, Sort,
};

/// An in-memory engine: each index is a map of keys to documents.
#[derive(Default)]
pub struct CollectionEngine {
    indexes: RwLock<HashMap<String, HashMap<String, Json>>>,
}

impl CollectionEngine {
    /// An empty collection engine.
    pub fn new() -> Self {
        Self::default()
    }

    /// The documents of `index`, by key.
    pub fn documents(&self, index: &str) -> Vec<Json> {
        self.indexes
            .read()
            .map(|indexes| {
                indexes
                    .get(index)
                    .map(|documents| documents.values().cloned().collect())
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    }

    fn key_of(key: &Json) -> String {
        match key {
            Json::String(text) => text.clone(),
            other => other.to_string(),
        }
    }
}

impl Engine for CollectionEngine {
    fn upsert<'a>(
        &'a self,
        index: &'a str,
        documents: &'a [Document],
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut indexes = self
                .indexes
                .write()
                .map_err(|_| laravel::Error::msg("the collection engine's lock is poisoned"))?;
            let stored = indexes.entry(index.to_owned()).or_default();
            for document in documents {
                stored.insert(Self::key_of(&document.key), document.to_json("id"));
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
            let mut indexes = self
                .indexes
                .write()
                .map_err(|_| laravel::Error::msg("the collection engine's lock is poisoned"))?;
            if let Some(stored) = indexes.get_mut(index) {
                for key in keys {
                    stored.remove(&Self::key_of(key));
                }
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
            let limit = clamp_search_limit(limit);
            let stored = self
                .indexes
                .read()
                .map_err(|_| laravel::Error::msg("the collection engine's lock is poisoned"))?
                .get(index)
                .cloned()
                .unwrap_or_default();

            let wanted = tokenize(terms);
            let mut scored: Vec<(f64, Json)> = Vec::new();
            for object in stored.values() {
                let document = Document {
                    key: object.get("id").cloned().unwrap_or(Json::Null),
                    fields: object.as_object().cloned().unwrap_or_default(),
                };
                if !passes(&document, filters) {
                    continue;
                }
                let score = score(&document, &wanted);
                if !wanted.is_empty() && score == 0.0 {
                    continue;
                }
                scored.push((score, object.clone()));
            }

            let total = scored.len() as u64;
            if sort.is_empty() {
                // Most relevant first, then the newest key.
                scored.sort_by(|(left_score, left), (right_score, right)| {
                    right_score
                        .partial_cmp(left_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| key_cmp(right, left))
                });
            } else {
                scored.sort_by(|(_, left), (_, right)| sort_cmp(left, right, sort));
            }

            let offset = offset as usize;
            let limit = limit as usize;
            let hits = scored
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|(score, object)| Hit {
                    key: object.get("id").cloned().unwrap_or(Json::Null),
                    document: Some(object),
                    score: Some(score),
                })
                .collect();

            Ok(Results::new(hits, total))
        })
    }

    fn flush<'a>(
        &'a self,
        index: &'a str,
    ) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(async move {
            let mut indexes = self
                .indexes
                .write()
                .map_err(|_| laravel::Error::msg("the collection engine's lock is poisoned"))?;
            indexes.remove(index);
            Ok(())
        })
    }
}

/// How many of the wanted terms the document's text holds, counting repeats.
fn score(document: &Document, wanted: &[String]) -> f64 {
    if wanted.is_empty() {
        return 1.0;
    }
    let text = document.text().to_lowercase();
    wanted
        .iter()
        .map(|term| text.matches(term.as_str()).count() as f64)
        .sum()
}

/// Compare two stored documents by their `id` keys, newest first.
fn key_cmp(left: &Json, right: &Json) -> std::cmp::Ordering {
    let left = left.get("id");
    let right = right.get("id");
    match (left.and_then(Json::as_i64), right.and_then(Json::as_i64)) {
        (Some(left), Some(right)) => left.cmp(&right),
        _ => format!("{left:?}").cmp(&format!("{right:?}")),
    }
}

/// Compare two stored documents by the requested sorts, in order.
fn sort_cmp(left: &Json, right: &Json, sort: &[Sort]) -> std::cmp::Ordering {
    for order in sort {
        let left = left.get(&order.field);
        let right = right.get(&order.field);
        let ordering = match (left.and_then(Json::as_f64), right.and_then(Json::as_f64)) {
            (Some(left), Some(right)) => left
                .partial_cmp(&right)
                .unwrap_or(std::cmp::Ordering::Equal),
            _ => format!("{left:?}").cmp(&format!("{right:?}")),
        };
        let ordering = if order.descending {
            ordering.reverse()
        } else {
            ordering
        };
        if ordering != std::cmp::Ordering::Equal {
            return ordering;
        }
    }
    std::cmp::Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Filter, Operator};
    use serde_json::json;

    fn doc(key: i64, title: &str, published: bool, rank: i64) -> Document {
        Document::new(
            key,
            serde_json::from_value(json!({ "title": title, "published": published, "rank": rank }))
                .unwrap(),
        )
    }

    #[tokio::test]
    async fn search_scores_term_frequency() {
        let engine = CollectionEngine::new();
        engine
            .upsert(
                "posts",
                &[
                    doc(1, "Rust for web developers", true, 30),
                    doc(2, "Go concurrency, rust futures", true, 10),
                    doc(3, "Rust rust rust", true, 20),
                ],
            )
            .await
            .unwrap();

        let found = engine
            .search("posts", "rust", &[], &[], 0, 10)
            .await
            .unwrap();
        assert_eq!(found.total, 3);
        // Three mentions beat one; the one-mention tie breaks by newest key.
        assert_eq!(found.keys(), [json!(3), json!(2), json!(1)]);
        assert_eq!(found.hits[0].score, Some(3.0));
    }

    #[tokio::test]
    async fn blank_terms_match_everything_and_filters_apply() {
        let engine = CollectionEngine::new();
        engine
            .upsert(
                "posts",
                &[doc(1, "Rust tips", true, 30), doc(2, "Go notes", false, 10)],
            )
            .await
            .unwrap();

        let found = engine
            .search(
                "posts",
                "",
                &[Filter::new("published", Operator::Eq, true)],
                &[],
                0,
                10,
            )
            .await
            .unwrap();
        assert_eq!(found.keys(), [json!(1)]);

        let found = engine
            .search("posts", "", &[], &[Sort::new("rank", false)], 0, 10)
            .await
            .unwrap();
        assert_eq!(found.keys(), [json!(2), json!(1)]);
    }

    #[tokio::test]
    async fn delete_and_flush_remove_documents() {
        let engine = CollectionEngine::new();
        engine
            .upsert("posts", &[doc(1, "Rust tips", true, 1)])
            .await
            .unwrap();
        engine.delete("posts", &[json!(1)]).await.unwrap();
        assert!(engine.documents("posts").is_empty());

        engine
            .upsert("posts", &[doc(2, "More rust", true, 1)])
            .await
            .unwrap();
        engine.flush("posts").await.unwrap();
        assert!(engine.documents("posts").is_empty());
    }
}
