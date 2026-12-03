use laravel::http::Request;

use crate::config::QueryBuilderConfig;
use crate::params::QueryParams;
use crate::query_builder::QueryBuilder;

/// The query-builder service: parses request query strings and builds
/// [`QueryBuilder`]s with the configured page-size defaults.
#[derive(Clone, Debug)]
pub struct QueryBuilderService {
    default_page_size: u32,
    max_page_size: u32,
}

impl QueryBuilderService {
    /// Build from the package config section.
    pub fn new(config: &QueryBuilderConfig) -> Self {
        Self {
            default_page_size: config.default_page_size.max(1),
            max_page_size: config.max_page_size.max(1),
        }
    }

    /// Parse the query string of an HTTP request into [`QueryParams`].
    pub fn from_request(&self, request: &Request) -> QueryParams {
        QueryParams::from_query_str(request.uri().query().unwrap_or(""))
    }

    /// Parse a raw query string into [`QueryParams`].
    pub fn from_query_str(&self, query: &str) -> QueryParams {
        QueryParams::from_query_str(query)
    }

    /// Start a builder over a collection, with the configured page-size
    /// defaults applied.
    pub fn builder<T>(&self, items: Vec<T>) -> QueryBuilder<T> {
        QueryBuilder::new(items)
            .default_page_size(self.default_page_size)
            .max_page_size(self.max_page_size)
    }

    /// The default page size.
    pub fn default_page_size(&self) -> u32 {
        self.default_page_size
    }

    /// The maximum page size.
    pub fn max_page_size(&self) -> u32 {
        self.max_page_size
    }
}
