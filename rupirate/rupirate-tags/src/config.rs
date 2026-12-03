use laravel::config::Section;

/// Configuration for the tags package.
#[derive(Clone, Section)]
pub struct TagsConfig {
    /// Default tag type when none is given (empty means untyped).
    #[env("TAGS_DEFAULT_TYPE", default = "")]
    pub default_type: String,
}
