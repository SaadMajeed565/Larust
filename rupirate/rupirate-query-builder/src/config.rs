use laravel::config::Section;

/// Configuration for the query-builder package.
#[derive(Clone, Section)]
pub struct QueryBuilderConfig {
    /// Default page size when `page[size]` is absent.
    #[env("QUERY_BUILDER_DEFAULT_PAGE_SIZE", default = 15)]
    pub default_page_size: u32,
    /// Hard cap on `page[size]` (larger values are clamped).
    #[env("QUERY_BUILDER_MAX_PAGE_SIZE", default = 100)]
    pub max_page_size: u32,
}
