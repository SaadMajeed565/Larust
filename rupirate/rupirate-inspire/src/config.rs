use laravel::config::Section;

/// Configuration for the inspire package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct InspireConfig {
    /// Show the "Inspire" heading above the quote on the page.
    #[env("INSPIRE_HEADER", default = true)]
    pub header: bool,
}
