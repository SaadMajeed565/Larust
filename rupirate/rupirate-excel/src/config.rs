use laravel::config::Section;

/// Configuration for the excel package.
///
/// Read from the environment when the provider's `config` hook runs.
/// Applications override it in `src/config/` like any other section.
#[derive(Clone, Section)]
pub struct ExcelConfig {
    /// Rows per chunk in a chunked import.
    #[env("EXCEL_CHUNK_SIZE", default = 1000)]
    pub chunk_size: usize,

    /// The CSV delimiter: the first byte of this string.
    #[env("EXCEL_CSV_DELIMITER", default = ",")]
    pub delimiter: String,

    /// Whether CSV files have a header row. When true, the first row
    /// becomes the sheet's headings and is skipped by data rows.
    #[env("EXCEL_CSV_HAS_HEADERS", default = true)]
    pub has_headers: bool,

    /// Whether XLSX sheets have a header row. When true, the first row
    /// of each sheet becomes its headings and is skipped by data rows.
    #[env("EXCEL_XLSX_HAS_HEADERS", default = true)]
    pub xlsx_has_headers: bool,
}
