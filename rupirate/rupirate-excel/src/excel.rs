//! The [`Excel`] service: read/write spreadsheets, import in chunks,
//! map rows to your own types.

use laravel::http::Download;

use crate::config::ExcelConfig;
use crate::error::{invalid_row, ExcelError};
use crate::spreadsheet::{Cell, Format, Row, Sheet, Spreadsheet};

/// Map a spreadsheet row to your own type.
///
/// ```rust
/// use rupirate_excel::{ExcelError, FromExcelRow, Row};
///
/// struct User {
///     name: String,
///     age: i64,
/// }
///
/// impl FromExcelRow for User {
///     fn from_row(row: Row<'_>) -> Result<Self, ExcelError> {
///         Ok(Self {
///             name: row
///                 .string_by_heading("Name")
///                 .ok_or_else(|| ExcelError::InvalidRow {
///                     row: row.index,
///                     message: "missing Name".into(),
///                 })?
///                 .to_owned(),
///             age: row
///                 .by_heading("Age")
///                 .and_then(|cell| cell.as_i64())
///                 .ok_or_else(|| ExcelError::InvalidRow {
///                     row: row.index,
///                     message: "Age is not a number".into(),
///                 })?,
///         })
///     }
/// }
/// ```
pub trait FromExcelRow: Sized {
    /// Build one value from a row. Return [`ExcelError::InvalidRow`]
    /// (see [`invalid_row`]) when the row can't be mapped.
    fn from_row(row: Row<'_>) -> Result<Self, ExcelError>;
}

impl FromExcelRow for Vec<Cell> {
    fn from_row(row: Row<'_>) -> Result<Self, ExcelError> {
        Ok(row.cells.to_vec())
    }
}

impl FromExcelRow for Vec<String> {
    fn from_row(row: Row<'_>) -> Result<Self, ExcelError> {
        Ok(row.cells.iter().map(Cell::to_string_value).collect())
    }
}

/// Write your own type as a spreadsheet row.
pub trait ToExcelRow {
    /// The headings for the sheet, in column order.
    fn headings() -> Vec<String>;

    /// The row's cells, in the same order as [`headings`](Self::headings).
    fn to_row(&self) -> Vec<Cell>;
}

/// The excel service. Resolve it from the container:
///
/// ```ignore
/// use laravel::container::Inject;
/// use rupirate_excel::Excel;
///
/// pub async fn export(excel: Inject<Excel>) -> laravel::Result<Download> {
///     let sheet = rupirate_excel::Spreadsheet::from_rows(
///         "Users",
///         ["Name", "Age"],
///         [vec![rupirate_excel::Cell::Text("Taylor".into()), rupirate_excel::Cell::Number(30.0)]],
///     );
///     Ok(excel.download_xlsx(&sheet, "users.xlsx")?)
/// }
/// ```
pub struct Excel {
    chunk_size: usize,
    csv_delimiter: u8,
    csv_has_headers: bool,
    xlsx_has_headers: bool,
}

impl Excel {
    /// Build from the package config.
    pub fn new(config: ExcelConfig) -> Self {
        Self {
            chunk_size: config.chunk_size.max(1),
            csv_delimiter: config.delimiter.as_bytes().first().copied().unwrap_or(b','),
            csv_has_headers: config.has_headers,
            xlsx_has_headers: config.xlsx_has_headers,
        }
    }

    /// The default chunk size for imports.
    pub fn chunk_size(&self) -> usize {
        self.chunk_size
    }

    /// Read XLSX bytes into a spreadsheet, with the configured header
    /// setting.
    pub fn read_xlsx(&self, bytes: &[u8]) -> Result<Spreadsheet, ExcelError> {
        Spreadsheet::from_xlsx_bytes(bytes, self.xlsx_has_headers)
    }

    /// Read CSV bytes into a spreadsheet, with the configured delimiter
    /// and header setting.
    pub fn read_csv(&self, bytes: &[u8]) -> Result<Spreadsheet, ExcelError> {
        Spreadsheet::from_csv_bytes(bytes, self.csv_delimiter, self.csv_has_headers)
    }

    /// Read bytes, guessing the format from the file extension.
    pub fn read(&self, bytes: &[u8], extension: &str) -> Result<Spreadsheet, ExcelError> {
        match Format::from_extension(extension) {
            Some(Format::Xlsx) => self.read_xlsx(bytes),
            Some(Format::Csv) => self.read_csv(bytes),
            None => Err(ExcelError::InvalidFormat(format!(
                "don't know how to read `.{extension}` files; use xlsx or csv"
            ))),
        }
    }

    /// Write a spreadsheet as XLSX bytes.
    pub fn write_xlsx(&self, spreadsheet: &Spreadsheet) -> Result<Vec<u8>, ExcelError> {
        spreadsheet.to_xlsx_bytes()
    }

    /// Write a spreadsheet's first sheet as CSV bytes.
    pub fn write_csv(&self, spreadsheet: &Spreadsheet) -> Result<Vec<u8>, ExcelError> {
        spreadsheet.to_csv_bytes(None, self.csv_delimiter)
    }

    /// A download response for an XLSX file, for a handler to return.
    pub fn download_xlsx(
        &self,
        spreadsheet: &Spreadsheet,
        filename: &str,
    ) -> Result<Download, ExcelError> {
        let bytes = self.write_xlsx(spreadsheet)?;
        Ok(Download::new(filename, bytes)
            .content_type("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"))
    }

    /// A download response for a CSV file, for a handler to return.
    pub fn download_csv(
        &self,
        spreadsheet: &Spreadsheet,
        filename: &str,
    ) -> Result<Download, ExcelError> {
        let bytes = self.write_csv(spreadsheet)?;
        Ok(Download::new(filename, bytes).content_type("text/csv"))
    }

    /// Map every data row of a sheet to `T`.
    pub fn rows_as<T: FromExcelRow>(&self, sheet: &Sheet) -> Result<Vec<T>, ExcelError> {
        sheet
            .data()
            .into_iter()
            .map(|row| {
                let index = row.index;
                T::from_row(row).map_err(|error| match error {
                    ExcelError::InvalidRow { message, .. } => invalid_row(index, message),
                    other => other,
                })
            })
            .collect()
    }

    /// Import an XLSX file in chunks: the callback runs once per chunk
    /// of data rows (the header row, when present, is skipped — read it
    /// from [`Sheet::headings`] first if you need it). Returns the number
    /// of data rows processed.
    ///
    /// `chunk_size` overrides the configured default for this import.
    /// XLSX files are fully parsed before chunking starts; chunking
    /// bounds how much your callback holds at once, not the parse.
    pub fn import_xlsx_in_chunks<F>(
        &self,
        bytes: &[u8],
        chunk_size: Option<usize>,
        mut on_chunk: F,
    ) -> Result<usize, ExcelError>
    where
        F: FnMut(Vec<Row<'_>>) -> Result<(), ExcelError>,
    {
        let spreadsheet = self.read_xlsx(bytes)?;
        self.import_in_chunks(spreadsheet, chunk_size, &mut on_chunk)
    }

    /// Import a CSV file in chunks, streaming records so the whole file
    /// never sits in memory. Returns the number of data rows processed.
    pub fn import_csv_in_chunks<F>(
        &self,
        bytes: &[u8],
        chunk_size: Option<usize>,
        mut on_chunk: F,
    ) -> Result<usize, ExcelError>
    where
        F: FnMut(Vec<Row<'_>>) -> Result<(), ExcelError>,
    {
        let chunk_size = chunk_size.unwrap_or(self.chunk_size).max(1);
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(self.csv_delimiter)
            .has_headers(self.csv_has_headers)
            .flexible(true)
            .from_reader(bytes);
        let headings: Vec<String> = if self.csv_has_headers {
            reader.headers()?.iter().map(str::to_owned).collect()
        } else {
            Vec::new()
        };
        let headings = std::rc::Rc::new(headings);
        let mut processed = 0;
        let mut chunk_rows: Vec<Vec<Cell>> = Vec::with_capacity(chunk_size);
        let mut base = usize::from(self.csv_has_headers);
        for record in reader.records() {
            let record = record?;
            chunk_rows.push(
                record
                    .iter()
                    .map(|field| Cell::Text(field.to_owned()))
                    .collect(),
            );
            processed += 1;
            if chunk_rows.len() >= chunk_size {
                let rows: Vec<Row<'_>> = chunk_rows
                    .iter()
                    .enumerate()
                    .map(|(offset, cells)| Row {
                        cells,
                        headings: headings.clone(),
                        index: base + offset,
                    })
                    .collect();
                on_chunk(rows)?;
                chunk_rows.clear();
                base += chunk_size;
            }
        }
        if !chunk_rows.is_empty() {
            let rows: Vec<Row<'_>> = chunk_rows
                .iter()
                .enumerate()
                .map(|(offset, cells)| Row {
                    cells,
                    headings: headings.clone(),
                    index: base + offset,
                })
                .collect();
            on_chunk(rows)?;
        }
        Ok(processed)
    }

    fn import_in_chunks<F>(
        &self,
        spreadsheet: Spreadsheet,
        chunk_size: Option<usize>,
        on_chunk: &mut F,
    ) -> Result<usize, ExcelError>
    where
        F: FnMut(Vec<Row<'_>>) -> Result<(), ExcelError>,
    {
        let chunk_size = chunk_size.unwrap_or(self.chunk_size).max(1);
        let sheet = spreadsheet
            .first_sheet()
            .ok_or_else(|| ExcelError::InvalidFormat("the file has no sheets".into()))?;
        let rows = sheet.data();
        let total = rows.len();
        for chunk in rows.chunks(chunk_size) {
            on_chunk(chunk.to_vec())?;
        }
        Ok(total)
    }
}

/// Build a spreadsheet from typed rows, with headings from the type.
pub fn from_typed_rows<T: ToExcelRow>(name: &str, rows: &[T]) -> Spreadsheet {
    Spreadsheet::from_rows(name, T::headings(), rows.iter().map(ToExcelRow::to_row))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spreadsheet::Spreadsheet;

    struct User {
        name: String,
        age: i64,
    }

    impl FromExcelRow for User {
        fn from_row(row: Row<'_>) -> Result<Self, ExcelError> {
            Ok(Self {
                name: row.string_by_heading("Name").unwrap_or("").to_owned(),
                age: row.by_heading("Age").and_then(Cell::as_i64).unwrap_or(0),
            })
        }
    }

    impl ToExcelRow for User {
        fn headings() -> Vec<String> {
            vec!["Name".into(), "Age".into()]
        }

        fn to_row(&self) -> Vec<Cell> {
            vec![Cell::Text(self.name.clone()), Cell::Number(self.age as f64)]
        }
    }

    fn config() -> ExcelConfig {
        ExcelConfig {
            chunk_size: 2,
            delimiter: ",".into(),
            has_headers: true,
            xlsx_has_headers: true,
        }
    }

    #[test]
    fn typed_rows_round_trip() {
        let users = vec![
            User {
                name: "Taylor".into(),
                age: 30,
            },
            User {
                name: "Abigail".into(),
                age: 25,
            },
        ];
        let sheet = from_typed_rows("Users", &users);
        let excel = Excel::new(config());
        let mapped = excel.rows_as::<User>(sheet.first_sheet().unwrap()).unwrap();
        assert_eq!(mapped.len(), 2);
        assert_eq!(mapped[0].name, "Taylor");
        assert_eq!(mapped[1].age, 25);
    }

    #[test]
    fn chunked_xlsx_import_counts_rows() {
        let sheet =
            Spreadsheet::from_rows("Data", ["n"], (0..7).map(|n| vec![Cell::Number(n as f64)]));
        let bytes = sheet.to_xlsx_bytes().unwrap();
        let excel = Excel::new(config());
        let mut sizes = Vec::new();
        let total = excel
            .import_xlsx_in_chunks(&bytes, None, |rows| {
                sizes.push(rows.len());
                Ok(())
            })
            .unwrap();
        assert_eq!(total, 7);
        assert_eq!(sizes, vec![2, 2, 2, 1]);
    }

    #[test]
    fn chunked_csv_import_streams() {
        let csv = "Name,Age\nTaylor,30\nAbigail,25\nDayle,40\n";
        let excel = Excel::new(config());
        let mut names = Vec::new();
        let total = excel
            .import_csv_in_chunks(csv.as_bytes(), None, |rows| {
                for row in rows {
                    names.push(row.string_by_heading("Name").unwrap().to_owned());
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(total, 3);
        assert_eq!(names, vec!["Taylor", "Abigail", "Dayle"]);
    }

    #[test]
    fn unknown_extension_is_an_error() {
        let excel = Excel::new(config());
        assert!(excel.read(b"junk", "ods").is_err());
    }
}
