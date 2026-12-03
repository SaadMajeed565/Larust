//! The Algolia engine for the framework's own `laravel::search`.
//!
//! The framework ships `database`, `meilisearch`, `typesense`, and
//! `turbopuffer` engines, and its docs name Algolia as the engine to
//! implement yourself. This is that engine: it adapts the standalone
//! [`AlgoliaEngine`](crate::AlgoliaEngine) to `laravel::search::Engine`, so a
//! searchable model can use Algolia with `SEARCH_ENGINE=algolia`.
//!
//! The provider registers it under the name `algolia`. The app selects it
//! either in `src/config/search.rs`:
//!
//! ```ignore
//! use laravel::config::search::{EngineConfig, Search};
//! use laravel::config::{self, Env};
//! use rupirate_scout::AlgoliaSettings;
//!
//! #[config::section]
//! fn search(env: &Env) -> Search {
//!     Search {
//!         engine: EngineConfig::custom("algolia")
//!             .settings(AlgoliaSettings {
//!                 app_id: env.get("ALGOLIA_APP_ID").unwrap_or_default(),
//!                 api_key: env.get("ALGOLIA_API_KEY").unwrap_or_default(),
//!             })
//!             .into(),
//!         ..Search::from_env(env)
//!     }
//! }
//! ```
//!
//! or by setting `SCOUT_DRIVER=algolia` with `ALGOLIA_APP_ID` /
//! `ALGOLIA_API_KEY`, in which case the provider reads the scout config.

use laravel::http::client::{self};
use serde_json::{json, Map, Value as Json};

use crate::algolia::AlgoliaEngine;
use crate::engine::{
    clamp_search_limit, Document as ScoutDocument, Engine as ScoutEngine,
    Filter as ScoutFilter, Operator as ScoutOperator, Sort as ScoutSort,
};
use crate::http::segment;
use laravel::search::{Document, Engine, Hits, Index, Operator, Ranking, Search};

/// The settings an app passes to the `algolia` engine through
/// `EngineConfig::custom("algolia").settings(..)`.
///
/// `Debug` is implemented by hand so the API key is never printed:
/// a derived `Debug` would show the key.
#[derive(Clone)]
pub struct AlgoliaSettings {
    /// The Algolia application ID.
    pub app_id: String,
    /// The Algolia API key.
    pub api_key: String,
}

impl std::fmt::Debug for AlgoliaSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AlgoliaSettings")
            .field("app_id", &self.app_id)
            .field("api_key", &"[redacted]")
            .finish()
    }
}

/// Algolia as a `laravel::search` engine, delegating to the standalone
/// [`AlgoliaEngine`].
pub struct AlgoliaFrameworkEngine {
    engine: AlgoliaEngine,
}

impl AlgoliaFrameworkEngine {
    /// An Algolia framework engine for `app_id`, authenticating with `api_key`.
    pub fn new(app_id: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self {
            engine: AlgoliaEngine::new(app_id, api_key),
        }
    }
}

impl Engine for AlgoliaFrameworkEngine {
    async fn upsert(&self, index: &Index, documents: &[Document]) -> laravel::Result<()> {
        let documents: Vec<ScoutDocument> = documents
            .iter()
            .map(|document| ScoutDocument::new(document.key.clone(), document.fields.clone()))
            .collect();
        self.engine.upsert(&index.name, &documents).await
    }

    async fn delete(&self, index: &Index, keys: &[Json]) -> laravel::Result<()> {
        self.engine.delete(&index.name, keys).await
    }

    async fn search(&self, index: &Index, search: &Search) -> laravel::Result<Hits> {
        // Algolia has no semantic search of its own here: a semantic or
        // hybrid search needs an embedder the engine doesn't provide.
        if !matches!(search.ranking, Ranking::Text) {
            return Err(laravel::Error::msg(
                "a semantic or hybrid search on Algolia needs embeddings; declare them on the model and use an \
                 engine with an embedder, or run a text search",
            ));
        }
        let filters: Vec<ScoutFilter> = search
            .filters
            .iter()
            .map(|filter| ScoutFilter {
                field: filter.field.clone(),
                operator: filter.operator.into(),
                value: filter.value.clone(),
            })
            .collect();
        let sort: Vec<ScoutSort> = search
            .sort
            .iter()
            .map(|sort| ScoutSort {
                field: sort.field.clone(),
                descending: sort.descending,
            })
            .collect();

        let limit = clamp_search_limit(search.limit.unwrap_or(1000));
        let results = self
            .engine
            .search(
                &index.name,
                &search.terms,
                &filters,
                &sort,
                search.offset,
                limit,
            )
            .await?;
        Ok(Hits::new(results.keys(), results.total).raw(results.raw))
    }

    async fn flush(&self, index: &Index) -> laravel::Result<()> {
        self.engine.flush(&index.name).await
    }

    /// Create the index when it's missing, and send the settings its marks
    /// derive: the text fields to search, highest weight first, and the
    /// filterable fields as facets. `PUT /settings` creates a missing index.
    async fn sync_index(&self, index: &Index) -> laravel::Result<()> {
        let mut searchable: Vec<&str> = index
            .fields
            .iter()
            .filter(|field| field.text.is_some())
            .map(|field| field.name)
            .collect();
        searchable.sort_by_key(|name| {
            std::cmp::Reverse(index.field(name).map_or(1, |field| field.weight))
        });
        let facets: Vec<&str> = index
            .fields
            .iter()
            .filter(|field| field.filter)
            .map(|field| field.name)
            .collect();
        let mut settings = Map::new();
        settings.insert("searchableAttributes".into(), json!(searchable));
        settings.insert("attributesForFaceting".into(), json!(facets));

        let url = self
            .engine
            .write_url(&format!("/1/indexes/{}/settings", segment(&index.name)));
        let request = client::put(url).json(settings);
        crate::http::successful(self.engine.request(request).send().await)?;

        Ok(())
    }

    async fn delete_index(&self, name: &str) -> laravel::Result<bool> {
        let url = self
            .engine
            .write_url(&format!("/1/indexes/{}", segment(name)));
        let request = client::delete(url);
        Ok(crate::http::found(self.engine.request(request).send().await)?.is_some())
    }
}

impl From<Operator> for ScoutOperator {
    fn from(operator: Operator) -> Self {
        match operator {
            Operator::Eq => Self::Eq,
            Operator::Ne => Self::Ne,
            Operator::Lt => Self::Lt,
            Operator::Le => Self::Le,
            Operator::Gt => Self::Gt,
            Operator::Ge => Self::Ge,
            Operator::In => Self::In,
            Operator::NotIn => Self::NotIn,
            _ => Self::Eq,
        }
    }
}
