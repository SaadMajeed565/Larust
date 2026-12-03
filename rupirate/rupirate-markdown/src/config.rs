use laravel::config::Section;

/// Configuration for the Markdown renderer.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct MarkdownConfig {
    /// Enable GitHub-flavored tables.
    #[env("MARKDOWN_TABLES", default = true)]
    pub tables: bool,

    /// Enable strikethrough (`~~text~~`).
    #[env("MARKDOWN_STRIKETHROUGH", default = true)]
    pub strikethrough: bool,

    /// Enable task lists (`- [ ]` / `- [x]`).
    #[env("MARKDOWN_TASKLISTS", default = true)]
    pub tasklists: bool,

    /// Enable footnotes (`[^1]`).
    #[env("MARKDOWN_FOOTNOTES", default = false)]
    pub footnotes: bool,

    /// Enable smart punctuation (quotes, dashes, ellipses).
    #[env("MARKDOWN_SMART_PUNCTUATION", default = false)]
    pub smart_punctuation: bool,
}
