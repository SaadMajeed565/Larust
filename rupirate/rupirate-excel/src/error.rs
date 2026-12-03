//! What can go wrong reading or writing a spreadsheet.

/// An excel error.
#[derive(Debug, thiserror::Error)]
pub enum ExcelError {
    /// The bytes aren't the format they claim to be, or the format
    /// isn't supported.
    #[error("invalid spreadsheet: {0}")]
    InvalidFormat(String),

    /// A row couldn't be mapped to the target type.
    #[error("row {row}: {message}")]
    InvalidRow {
        /// The 0-based row in the sheet.
        row: usize,
        /// What was wrong.
        message: String,
    },

    /// A cell couldn't be read as the requested type.
    #[error("cell {row}:{col}: expected {expected}, found {found}")]
    InvalidCell {
        /// The 0-based row in the sheet.
        row: usize,
        /// The 0-based column in the sheet.
        col: usize,
        /// The type the caller wanted.
        expected: &'static str,
        /// What the cell actually holds.
        found: String,
    },

    /// The sheet has no rows at all.
    #[error("the sheet `{0}` is empty")]
    EmptySheet(String),

    /// A sheet by that name doesn't exist.
    #[error("no sheet named `{0}`")]
    NoSuchSheet(String),

    /// The underlying reader or writer failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),

    /// The XLSX reader failed.
    #[error(transparent)]
    XlsxRead(#[from] calamine::Error),

    /// The XLSX file itself failed to open.
    #[error(transparent)]
    XlsxOpen(#[from] calamine::XlsxError),

    /// The CSV reader or writer failed.
    #[error(transparent)]
    Csv(#[from] csv::Error),

    /// The XLSX writer failed.
    #[error(transparent)]
    XlsxWrite(#[from] rust_xlsxwriter::XlsxError),
}

/// A row that couldn't be mapped, as a [`ExcelError::InvalidRow`].
pub fn invalid_row(row: usize, message: impl Into<String>) -> ExcelError {
    ExcelError::InvalidRow {
        row,
        message: message.into(),
    }
}
