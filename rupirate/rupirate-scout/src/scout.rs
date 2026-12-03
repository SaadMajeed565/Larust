//! The `Scout` service: the entry point apps use. It holds one engine and an
//! index prefix, and turns [`Searchable`] values into documents for it.

use std::sync::Arc;

use crate::algolia::AlgoliaEngine;
use crate::collection::CollectionEngine;
use crate::config::ScoutConfig;
use crate::engine::{Document, Engine, Query};
use crate::meilisearch::MeilisearchEngine;
use crate::searchable::Searchable;
use crate::typesense::TypesenseEngine;

/// Search over any [`Searchable`] value, on the configured engine.
pub struct Scout {
    engine: Arc<dyn Engine>,
    prefix: String,
    driver: String,
}

impl Scout {
    /// A `Scout` on `engine`, prefixing every index name with `prefix`.
    pub fn new(
        engine: Arc<dyn Engine>,
        prefix: impl Into<String>,
        driver: impl Into<String>,
    ) -> Self {
        Self {
            engine,
            prefix: prefix.into(),
            driver: driver.into(),
        }
    }

    /// A `Scout` on the engine `config` names. Fails on an unknown driver.
    pub fn from_config(config: &ScoutConfig) -> laravel::Result<Self> {
        let driver = config.driver.trim().to_ascii_lowercase();
        let engine: Arc<dyn Engine> = match driver.as_str() {
            "collection" => Arc::new(CollectionEngine::new()),
            "meilisearch" => Arc::new(MeilisearchEngine::new(
                config.meilisearch_host.clone(),
                (!config.meilisearch_key.is_empty()).then(|| config.meilisearch_key.clone()),
            )),
            "algolia" => Arc::new(AlgoliaEngine::new(
                config.algolia_app_id.clone(),
                config.algolia_api_key.clone(),
            )),
            "typesense" => Arc::new(TypesenseEngine::new(
                config.typesense_host.clone(),
                config.typesense_port,
                config.typesense_protocol.clone(),
                config.typesense_api_key.clone(),
            )),
            other => {
                return Err(laravel::Error::msg(format!(
                    "`SCOUT_DRIVER` is `{other}`, which isn't a search engine: use `collection`, `meilisearch`, \
                     `algolia`, or `typesense`"
                )));
            }
        };
        Ok(Self::new(engine, config.prefix.clone(), driver))
    }

    /// The driver name this scout uses.
    pub fn driver(&self) -> &str {
        &self.driver
    }

    /// The index prefix.
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// The index name with the prefix applied.
    pub fn index_name(&self, index: &str) -> String {
        format!("{}{index}", self.prefix)
    }

    /// Search `index` for `terms`. Blank terms match every document.
    pub fn search(&self, index: &str, terms: impl Into<String>) -> Query<'_> {
        Query::new(self.engine.as_ref(), self.index_name(index), terms)
    }

    /// Index one record: its key and searchable array go to its index.
    pub async fn index_record<T: Searchable>(&self, record: &T) -> laravel::Result<()> {
        let document = Document::new(record.searchable_key(), record.to_searchable_array());
        self.engine
            .upsert(
                &self.index_name(&record.searchable_as()),
                std::slice::from_ref(&document),
            )
            .await
    }

    /// Index many records of the same type at once.
    pub async fn index_records<T: Searchable>(&self, records: &[T]) -> laravel::Result<()> {
        if records.is_empty() {
            return Ok(());
        }
        let documents: Vec<Document> = records
            .iter()
            .map(|record| Document::new(record.searchable_key(), record.to_searchable_array()))
            .collect();
        let index = records[0].searchable_as();
        self.engine
            .upsert(&self.index_name(&index), &documents)
            .await
    }

    /// Remove one record from its index.
    pub async fn delete_record<T: Searchable>(&self, record: &T) -> laravel::Result<()> {
        self.engine
            .delete(
                &self.index_name(&record.searchable_as()),
                &[record.searchable_key()],
            )
            .await
    }

    /// Remove every document from `index`.
    pub async fn flush(&self, index: &str) -> laravel::Result<()> {
        self.engine.flush(&self.index_name(index)).await
    }
}
