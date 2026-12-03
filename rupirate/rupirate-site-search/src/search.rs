use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

use crate::config::SiteSearchConfig;

/// A searchable document: a page, a post, a product — anything with a
/// title, body text, and a URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Document {
    /// Stable id, e.g. `post-42` or the page URL.
    pub id: String,
    /// Title — matches here score higher.
    pub title: String,
    /// Body text.
    pub content: String,
    /// URL to link to.
    pub url: String,
    /// Free-form kind, e.g. `post`, `page`, `product`.
    pub kind: String,
}

impl Document {
    /// A document with an empty `kind`.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        content: impl Into<String>,
        url: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            content: content.into(),
            url: url.into(),
            kind: String::new(),
        }
    }

    /// Set the document kind.
    pub fn kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = kind.into();
        self
    }
}

/// Anything that can be turned into a searchable [`Document`].
///
/// Implement it for a model, then index with
/// `search.index_items(posts.iter().map(Post::search_document))`.
pub trait Searchable {
    /// The document this record should be searchable as.
    fn search_document(&self) -> Document;
}

/// One search hit, with its relevance score.
#[derive(Clone, Debug, Serialize)]
pub struct SearchResult {
    pub document: Document,
    pub score: u32,
}

/// Common English stopwords, skipped when indexing and searching.
pub const STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "of", "to", "in", "on", "for", "with", "at", "by",
    "from", "is", "are", "was", "were", "be", "been", "it", "its", "this", "that", "these",
    "those", "as", "if", "then", "than", "so", "such", "no", "not", "do", "does", "did", "can",
    "could", "will", "would", "should", "i", "you", "he", "she", "we", "they", "my", "your", "his",
    "her", "our", "their",
];

/// Split text into lowercase terms, dropping stopwords and short terms.
pub fn tokenize(text: &str, min_term_length: usize) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .filter(|word| word.chars().count() >= min_term_length)
        .filter(|word| !STOPWORDS.contains(&word.as_str()))
        .collect()
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct IndexData {
    documents: HashMap<String, Document>,
    /// term -> doc id -> occurrences (title occurrences are stored
    /// separately so they can be boosted at search time).
    title_terms: HashMap<String, HashMap<String, u32>>,
    content_terms: HashMap<String, HashMap<String, u32>>,
}

/// In-memory inverted index over [`Document`]s.
///
/// Cloneable and cheap to share: clones point at the same index.
#[derive(Clone, Debug, Default)]
pub struct SiteSearch {
    index: Arc<RwLock<IndexData>>,
    title_boost: u32,
    results_limit: usize,
    min_term_length: usize,
    index_path: String,
}

impl SiteSearch {
    /// Defaults: title boost 3, 10 results, min term length 2.
    pub fn new() -> Self {
        Self {
            index: Arc::new(RwLock::new(IndexData::default())),
            title_boost: 3,
            results_limit: 10,
            min_term_length: 2,
            index_path: "storage/app/site-search-index.json".to_string(),
        }
    }

    /// Build from the package config section.
    pub fn from_config(config: &SiteSearchConfig) -> Self {
        Self {
            index: Arc::new(RwLock::new(IndexData::default())),
            title_boost: config.title_boost.max(1),
            results_limit: config.results_limit.max(1),
            min_term_length: config.min_term_length.max(1),
            index_path: config.index_path.clone(),
        }
    }

    /// How much more a title match is worth than a content match.
    pub fn title_boost(&self) -> u32 {
        self.title_boost
    }

    /// Maximum results a search returns.
    pub fn results_limit(&self) -> usize {
        self.results_limit
    }

    /// Default index file path.
    pub fn index_path(&self) -> &str {
        &self.index_path
    }

    /// Index (or re-index) one document, replacing any previous version.
    pub fn index(&self, document: Document) {
        self.index_items(std::iter::once(document));
    }

    /// Index many documents.
    pub fn index_items(&self, documents: impl IntoIterator<Item = Document>) {
        let mut index = self.index.write().unwrap_or_else(|e| e.into_inner());
        for document in documents {
            self.remove_from(&mut index, &document.id);
            for term in tokenize(&document.title, self.min_term_length) {
                *index
                    .title_terms
                    .entry(term)
                    .or_default()
                    .entry(document.id.clone())
                    .or_default() += 1;
            }
            for term in tokenize(&document.content, self.min_term_length) {
                *index
                    .content_terms
                    .entry(term)
                    .or_default()
                    .entry(document.id.clone())
                    .or_default() += 1;
            }
            index.documents.insert(document.id.clone(), document);
        }
    }

    /// Index anything implementing [`Searchable`].
    pub fn index_searchable(&self, items: impl IntoIterator<Item = impl Searchable>) {
        self.index_items(items.into_iter().map(|item| item.search_document()));
    }

    /// Remove a document from the index. Returns `true` when it existed.
    pub fn remove(&self, id: &str) -> bool {
        let mut index = self.index.write().unwrap_or_else(|e| e.into_inner());
        self.remove_from(&mut index, id)
    }

    fn remove_from(&self, index: &mut IndexData, id: &str) -> bool {
        let existed = index.documents.remove(id).is_some();
        if existed {
            for postings in index.title_terms.values_mut() {
                postings.remove(id);
            }
            for postings in index.content_terms.values_mut() {
                postings.remove(id);
            }
            index.title_terms.retain(|_, postings| !postings.is_empty());
            index
                .content_terms
                .retain(|_, postings| !postings.is_empty());
        }
        existed
    }

    /// Remove every document.
    pub fn clear(&self) {
        let mut index = self.index.write().unwrap_or_else(|e| e.into_inner());
        *index = IndexData::default();
    }

    /// Number of indexed documents.
    pub fn len(&self) -> usize {
        self.index
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .documents
            .len()
    }

    /// `true` when the index holds no documents.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Search, best matches first. Terms are ANDed: every term must
    /// appear in a document (in title or content) for it to match.
    pub fn search(&self, query: &str) -> Vec<SearchResult> {
        self.search_limited(query, self.results_limit)
    }

    /// Search, with an explicit result limit.
    pub fn search_limited(&self, query: &str, limit: usize) -> Vec<SearchResult> {
        let terms = tokenize(query, self.min_term_length);
        if terms.is_empty() {
            return Vec::new();
        }
        let index = self.index.read().unwrap_or_else(|e| e.into_inner());
        let mut scores: HashMap<String, u32> = HashMap::new();
        let mut matched_terms: HashMap<String, usize> = HashMap::new();
        for term in &terms {
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            if let Some(postings) = index.title_terms.get(term) {
                for (id, count) in postings {
                    *scores.entry(id.clone()).or_default() += count * self.title_boost;
                    seen.insert(id.clone());
                }
            }
            if let Some(postings) = index.content_terms.get(term) {
                for (id, count) in postings {
                    *scores.entry(id.clone()).or_default() += *count;
                    seen.insert(id.clone());
                }
            }
            for id in seen {
                *matched_terms.entry(id).or_default() += 1;
            }
        }
        let mut results: Vec<SearchResult> = scores
            .into_iter()
            .filter(|(id, _)| matched_terms.get(id).copied().unwrap_or(0) >= terms.len())
            .filter_map(|(id, score)| {
                index.documents.get(&id).map(|document| SearchResult {
                    document: document.clone(),
                    score,
                })
            })
            .collect();
        // Best score first; ties broken by title for determinism.
        results.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.document.title.cmp(&b.document.title))
        });
        results.truncate(limit);
        results
    }

    /// Save the index (documents only) as JSON.
    pub fn save_to_file(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let index = self.index.read().unwrap_or_else(|e| e.into_inner());
        let docs: Vec<&Document> = index.documents.values().collect();
        let json = serde_json::to_string_pretty(&docs)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, json)
    }

    /// Load documents from a file written by [`Self::save_to_file`] and
    /// index them (replacing the current index).
    pub fn load_from_file(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let json = std::fs::read_to_string(path)?;
        let docs: Vec<Document> = serde_json::from_str(&json)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        self.clear();
        self.index_items(docs);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search() -> SiteSearch {
        let search = SiteSearch::new();
        search.index(Document::new(
            "1",
            "Rust basics",
            "Learn the Rust language from scratch.",
            "/rust",
        ));
        search.index(Document::new(
            "2",
            "Laravel Rust",
            "Laravel, now in Rust, with routing.",
            "/laravel",
        ));
        search.index(Document::new(
            "3",
            "Cooking",
            "Rustic bread recipes and Rust ovens.",
            "/cooking",
        ));
        search
    }

    #[test]
    fn tokenize_drops_stopwords_and_short_terms() {
        assert_eq!(
            tokenize("The quick brown fox", 2),
            vec!["quick", "brown", "fox"]
        );
        assert_eq!(tokenize("a I x", 2), Vec::<String>::new());
    }

    #[test]
    fn title_matches_rank_above_content_matches() {
        let results = search().search("rust");
        // "Rust basics" (title) and "Laravel Rust" (title) beat "Cooking"
        // (content only).
        assert_eq!(results.len(), 3);
        assert!(results[2].document.id == "3");
        assert!(results[0].score > results[2].score);
    }

    #[test]
    fn terms_are_anded() {
        let results = search().search("rust laravel");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].document.id, "2");
    }

    #[test]
    fn remove_and_reindex_work() {
        let search = search();
        assert!(search.remove("2"));
        assert!(!search.remove("2"));
        assert_eq!(search.search("laravel").len(), 0);
        search.index(Document::new(
            "2",
            "Laravel Rust",
            "Back again.",
            "/laravel",
        ));
        assert_eq!(search.search("laravel").len(), 1);
    }

    #[test]
    fn save_and_load_round_trip() {
        let dir =
            std::env::temp_dir().join(format!("rupirate-site-search-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("index.json");
        let search = search();
        search.save_to_file(&path).unwrap();
        let loaded = SiteSearch::new();
        loaded.load_from_file(&path).unwrap();
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded.search("rust").len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
