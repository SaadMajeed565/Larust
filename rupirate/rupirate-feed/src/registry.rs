//! A registry of named feeds, served at `GET /feed/{name}`.

use std::collections::HashMap;
use std::sync::RwLock;

use crate::feed::Feed;

/// A feed builder: a function that builds the feed on each request.
pub type FeedBuilder = Box<dyn Fn() -> Feed + Send + Sync + 'static>;

/// Named feeds. Register builders, then the provider's `GET /feed/{name}`
/// route renders them (RSS by default, `?format=atom` or `?format=json`).
#[derive(Default)]
pub struct FeedRegistry {
    builders: RwLock<HashMap<String, FeedBuilder>>,
}

impl FeedRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &self,
        name: impl Into<String>,
        builder: impl Fn() -> Feed + Send + Sync + 'static,
    ) {
        self.builders
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name.into(), Box::new(builder));
    }

    pub fn build(&self, name: &str) -> Option<Feed> {
        self.builders
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(name)
            .map(|b| b())
    }

    pub fn names(&self) -> Vec<String> {
        self.builders
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect()
    }
}
