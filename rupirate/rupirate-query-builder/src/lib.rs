//! Query Builder — API filtering, sorting, includes and pagination.
//!
//! Spatie `spatie/laravel-query-builder` style, for collections:
//!
//! ```ignore
//! use rupirate_query_builder::{AllowedFilter, AllowedSort, QueryBuilder, QueryParams};
//!
//! let params = QueryParams::from_query_str("filter[name]=taylor&sort=-id&page[size]=10");
//! let page = QueryBuilder::new(posts)
//!     .allowed_filters([AllowedFilter::exact("name", |p: &Post| p.name.as_str())])
//!     .allowed_sorts([AllowedSort::by_key("id", |p: &Post| p.id)])
//!     .paginate(&params);
//! ```

pub mod config;
pub mod params;
pub mod provider;
pub mod query_builder;
pub mod service;

pub use config::QueryBuilderConfig;
pub use params::{FilterOp, FilterValue, QueryParams, SortDir};
pub use provider::QueryBuilderServiceProvider;
pub use query_builder::{AllowedFilter, AllowedSort, Page, QueryBuilder};
pub use service::QueryBuilderService;
