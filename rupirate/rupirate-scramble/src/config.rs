use laravel::config::Section;

/// Configuration for the scramble package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Debug, Section)]
pub struct ScrambleConfig {
    /// The title shown in the generated OpenAPI document's `info` block.
    #[env("SCRAMBLE_TITLE", default = "API Documentation")]
    pub title: String,

    /// The API version reported in the document's `info` block.
    #[env("SCRAMBLE_VERSION", default = "1.0.0")]
    pub version: String,

    /// A description of the API, shown in the document's `info` block.
    #[env("SCRAMBLE_DESCRIPTION", default = "")]
    pub description: String,

    /// Server URLs for the document's `servers` block, comma-separated.
    /// Empty means no `servers` entry.
    #[env("SCRAMBLE_SERVERS", default = "")]
    pub servers: String,

    /// Where `scramble:export` writes the document by default.
    #[env("SCRAMBLE_OUTPUT", default = "openapi.json")]
    pub output_path: String,

    /// URI patterns excluded from the document, comma-separated.
    /// A pattern ending in `/*` excludes everything under that prefix;
    /// any other pattern excludes one exact URI.
    #[env(
        "SCRAMBLE_EXCLUDE_PATHS",
        default = "/docs,/docs/*,/up"
    )]
    pub exclude_paths: String,

    /// Add a `bearerAuth` HTTP security scheme and require it on every
    /// operation that doesn't declare its own security.
    #[env("SCRAMBLE_BEARER_AUTH", default = false)]
    pub bearer_auth: bool,

    /// The title of the HTML documentation page `scramble:export --ui` writes.
    #[env("SCRAMBLE_UI_TITLE", default = "API Documentation")]
    pub ui_title: String,
}

impl ScrambleConfig {
    /// The configured server URLs, split on commas.
    pub fn server_urls(&self) -> Vec<String> {
        self.servers
            .split(',')
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The configured exclude patterns, split on commas.
    pub fn exclude_patterns(&self) -> Vec<String> {
        self.exclude_paths
            .split(',')
            .map(str::trim)
            .filter(|pattern| !pattern.is_empty())
            .map(str::to_owned)
            .collect()
    }
}
