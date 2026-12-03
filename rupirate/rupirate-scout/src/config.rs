use laravel::config::Section;

/// Configuration for the scout package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct ScoutConfig {
    /// Which engine the `Scout` service uses: `collection` (in-memory),
    /// `meilisearch`, `algolia`, or `typesense`.
    #[env("SCOUT_DRIVER", default = "collection")]
    pub driver: String,

    /// Prefix prepended to every index name, so apps sharing a search service
    /// don't collide (e.g. `staging_`).
    #[env("SCOUT_PREFIX", default = "")]
    pub prefix: String,

    /// Meilisearch server URL.
    #[env("MEILISEARCH_HOST", default = "http://127.0.0.1:7700")]
    pub meilisearch_host: String,

    /// Meilisearch master or API key. Empty for a local server without one.
    #[env("MEILISEARCH_KEY", default = "")]
    pub meilisearch_key: String,

    /// Algolia application ID.
    #[env("ALGOLIA_APP_ID", default = "")]
    pub algolia_app_id: String,

    /// Algolia API key (search key for reading, admin key for writing).
    #[env("ALGOLIA_API_KEY", default = "")]
    pub algolia_api_key: String,

    /// Typesense server host.
    #[env("TYPESENSE_HOST", default = "localhost")]
    pub typesense_host: String,

    /// Typesense server port.
    #[env("TYPESENSE_PORT", default = 8108)]
    pub typesense_port: u16,

    /// Typesense server protocol: `http` or `https`.
    #[env("TYPESENSE_PROTOCOL", default = "http")]
    pub typesense_protocol: String,

    /// Typesense API key.
    #[env("TYPESENSE_API_KEY", default = "")]
    pub typesense_api_key: String,
}
