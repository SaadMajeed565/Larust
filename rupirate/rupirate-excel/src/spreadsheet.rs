//! The spreadsheet model: [`Cell`], [`Row`], [`Sheet`], [`Spreadsheet`].
//!
//! Framework-free: nothing here knows about Laravel, so it is usable
//! from any Rust code and trivially unit-testable.

use std::io::Cursor;
use std::rc::Rc;

use calamine::{Data, Reader, Xlsx};

use crate::error::ExcelError;

/// A spreadsheet format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Excel 2007+ (`.xlsx`).
    Xlsx,
    /// Comma-separated values (`.csv`).
    Csv,
}

impl Format {
    /// Guess the format from a file extension (`xlsx`, `csv`), or `None`.
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "xlsx" => Some(Self::Xlsx),
            "csv" => Some(Self::Csv),
            _ => None,
        }
    }
}

/// One cell of a spreadsheet.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    /// No value.
    Empty,
    /// Text.
    Text(String),
    /// A number. Integers read from XLSX arrive as floats; use
    /// [`as_i64`](Self::as_i64) when you need an integer.
    Number(f64),
    /// `TRUE` / `FALSE`.
    Bool(bool),
    /// An Excel date/time serial number (days since 1899-12-30, with the
    /// time as the fractional part). Kept as the raw serial so no
    /// information is lost; convert it with your date library of choice.
    DateTime(f64),
}

impl Cell {
    /// The cell as text, or `None` for [`Cell::Empty`]. Numbers render
    /// without a trailing `.0` when they are whole.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Cell::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The cell as a string: text as-is, numbers without a trailing
    /// `.0` when whole, booleans as `true`/`false`, dates as their
    /// serial, empty as `""`.
    pub fn to_string_value(&self) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Text(text) => text.clone(),
            Cell::Number(number) => format_number(*number),
            Cell::Bool(value) => value.to_string(),
            Cell::DateTime(serial) => format_number(*serial),
        }
    }

    /// The cell as a number: numbers as-is, text parsed as a number,
    /// booleans as `1`/`0`, dates as their serial. `None` otherwise.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Cell::Number(number) => Some(*number),
            Cell::Text(text) => text.trim().parse().ok(),
            Cell::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
            Cell::DateTime(serial) => Some(*serial),
            Cell::Empty => None,
        }
    }

    /// The cell as an integer: whole numbers, text parsed as an integer,
    /// booleans as `1`/`0`. `None` for fractions and non-numbers.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Cell::Number(number) if number.fract() == 0.0 => Some(*number as i64),
            Cell::Text(text) => text.trim().parse().ok(),
            Cell::Bool(value) => Some(if *value { 1 } else { 0 }),
            _ => None,
        }
    }

    /// The cell as a boolean: booleans as-is, `1`/`0`, and the text
    /// `true`/`false`/`yes`/`no` (case-insensitive).
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Cell::Bool(value) => Some(*value),
            Cell::Number(number) if *number == 1.0 => Some(true),
            Cell::Number(number) if *number == 0.0 => Some(false),
            Cell::Text(text) => match text.trim().to_ascii_lowercase().as_str() {
                "true" | "yes" | "1" => Some(true),
                "false" | "no" | "0" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    /// Whether the cell holds no value.
    pub fn is_empty(&self) -> bool {
        matches!(self, Cell::Empty)
    }
}

impl From<&Data> for Cell {
    fn from(value: &Data) -> Self {
        match value {
            Data::Empty => Cell::Empty,
            Data::String(text) => Cell::Text(text.clone()),
            Data::Float(number) => Cell::Number(*number),
            Data::Int(number) => Cell::Number(*number as f64),
            Data::Bool(value) => Cell::Bool(*value),
            Data::DateTime(datetime) => Cell::DateTime(datetime.as_f64()),
            Data::DateTimeIso(text) => Cell::Text(text.clone()),
            Data::DurationIso(text) => Cell::Text(text.clone()),
            Data::Error(_) => Cell::Empty,
        }
    }
}

impl From<String> for Cell {
    fn from(value: String) -> Self {
        Cell::Text(value)
    }
}

impl From<&str> for Cell {
    fn from(value: &str) -> Self {
        Cell::Text(value.to_owned())
    }
}

impl From<f64> for Cell {
    fn from(value: f64) -> Self {
        Cell::Number(value)
    }
}

impl From<i64> for Cell {
    fn from(value: i64) -> Self {
        Cell::Number(value as f64)
    }
}

impl From<bool> for Cell {
    fn from(value: bool) -> Self {
        Cell::Bool(value)
    }
}

fn format_number(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1e15 {
        format!("{}", number as i64)
    } else {
        format!("{number}")
    }
}

/// One row of a sheet, borrowed, with its headings attached so columns
/// can be read by name. The headings are shared between a sheet's rows,
/// so cloning a row is cheap.
#[derive(Debug, Clone)]
pub struct Row<'a> {
    /// The row's cells.
    pub cells: &'a [Cell],
    /// The sheet's headings (the first row, stringified), or empty when
    /// the sheet has no header row.
    pub headings: Rc<Vec<String>>,
    /// The row's 0-based index in the sheet, headings included.
    pub index: usize,
}

impl<'a> Row<'a> {
    /// The cell at column `index`, or `None` past the end of the row.
    pub fn cell(&self, index: usize) -> Option<&'a Cell> {
        self.cells.get(index)
    }

    /// The cell under heading `name`, or `None` when the sheet has no
    /// such heading or the row is too short.
    pub fn by_heading(&self, name: &str) -> Option<&'a Cell> {
        let index = self.headings.iter().position(|heading| heading == name)?;
        self.cells.get(index)
    }

    /// The cell at column `index` as text.
    pub fn string(&self, index: usize) -> Option<&'a str> {
        self.cell(index).and_then(Cell::as_str)
    }

    /// The cell under heading `name` as text.
    pub fn string_by_heading(&self, name: &str) -> Option<&'a str> {
        self.by_heading(name).and_then(Cell::as_str)
    }

    /// Whether every cell is empty.
    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(Cell::is_empty)
    }
}

/// One sheet of a spreadsheet: a name and a grid of cells.
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    /// The sheet's name.
    pub name: String,
    /// Rows of cells. Row 0 is the header row when [`has_headers`](Self::has_headers) is true.
    pub rows: Vec<Vec<Cell>>,
    /// Whether row 0 holds headings. True for sheets read from a file
    /// with headers; set it yourself for sheets you build.
    pub has_headers: bool,
}

impl Sheet {
    /// An empty sheet.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), rows: Vec::new(), has_headers: false }
    }

    /// The headings: row 0 stringified, or empty when the sheet has no
    /// header row.
    pub fn headings(&self) -> Vec<String> {
        if !self.has_headers {
            return Vec::new();
        }
        self.rows
            .first()
            .map(|row| row.iter().map(Cell::to_string_value).collect())
            .unwrap_or_default()
    }

    /// The data rows: every row except the header row when
    /// [`has_headers`](Self::has_headers) is true, else every row.
    pub fn data_rows(&self) -> &[Vec<Cell>] {
        if self.has_headers && !self.rows.is_empty() {
            &self.rows[1..]
        } else {
            &self.rows[..]
        }
    }

    /// Every row as a [`Row`] with headings attached (header row
    /// included, at index 0).
    pub fn rows(&self) -> Vec<Row<'_>> {
        let headings = Rc::new(self.headings());
        self.rows
            .iter()
            .enumerate()
            .map(|(index, cells)| Row { cells, headings: headings.clone(), index })
            .collect()
    }

    /// Every data row as a [`Row`] with headings attached.
    pub fn data(&self) -> Vec<Row<'_>> {
        let headings = Rc::new(self.headings());
        self.data_rows()
            .iter()
            .enumerate()
            .map(|(offset, cells)| Row {
                cells,
                headings: headings.clone(),
                index: offset + usize::from(self.has_headers),
            })
            .collect()
    }

    /// The cell at row `row`, column `col`.
    pub fn get(&self, row: usize, col: usize) -> Option<&Cell> {
        self.rows.get(row)?.get(col)
    }

    /// Number of rows, headings included.
    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Number of columns in the widest row.
    pub fn column_count(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }
}

/// A whole spreadsheet: one or more named sheets.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spreadsheet {
    /// The sheets, in file order.
    pub sheets: Vec<Sheet>,
}

impl Spreadsheet {
    /// An empty spreadsheet.
    pub fn new() -> Self {
        Self { sheets: Vec::new() }
    }

    /// Read an XLSX file from bytes. When `has_headers` is true, the
    /// first row of each sheet becomes its headings.
    pub fn from_xlsx_bytes(bytes: &[u8], has_headers: bool) -> Result<Self, ExcelError> {
        let mut workbook: Xlsx<Cursor<&[u8]>> = Xlsx::new(Cursor::new(bytes))?;
        let mut sheets = Vec::new();
        for (name, range) in workbook.worksheets() {
            let rows = range
                .rows()
                .map(|row| row.iter().map(Cell::from).collect())
                .collect();
            sheets.push(Sheet { name, rows, has_headers });
        }
        Ok(Self { sheets })
    }

    /// Read a CSV file from bytes. `delimiter` is one byte (`,` by
    /// default); when `has_headers` is true, the first record becomes
    /// the sheet's headings.
    pub fn from_csv_bytes(bytes: &[u8], delimiter: u8, has_headers: bool) -> Result<Self, ExcelError> {
        let mut reader = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .has_headers(has_headers)
            .flexible(true)
            .from_reader(bytes);
        let mut rows: Vec<Vec<Cell>> = Vec::new();
        if has_headers {
            let headers = reader.headers()?.iter().map(|h| Cell::Text(h.to_owned())).collect();
            rows.push(headers);
        }
        for record in reader.records() {
            let record = record?;
            rows.push(record.iter().map(|field| Cell::Text(field.to_owned())).collect());
        }
        Ok(Self {
            sheets: vec![Sheet { name: "Sheet1".into(), rows, has_headers }],
        })
    }

    /// Read bytes as `format`. The first row is treated as headings.
    pub fn from_bytes(bytes: &[u8], format: Format) -> Result<Self, ExcelError> {
        match format {
            Format::Xlsx => Self::from_xlsx_bytes(bytes, true),
            Format::Csv => Self::from_csv_bytes(bytes, b',', true),
        }
    }

    /// The first sheet, or `None` when the file has no sheets.
    pub fn first_sheet(&self) -> Option<&Sheet> {
        self.sheets.first()
    }

    /// The sheet named `name`, or `None`.
    pub fn sheet(&self, name: &str) -> Option<&Sheet> {
        self.sheets.iter().find(|sheet| sheet.name == name)
    }

    /// Build a spreadsheet from one sheet of raw rows.
    pub fn from_rows(
        name: impl Into<String>,
        headings: impl IntoIterator<Item = impl Into<String>>,
        rows: impl IntoIterator<Item = Vec<Cell>>,
    ) -> Self {
        let headings: Vec<Cell> = headings.into_iter().map(|h| Cell::Text(h.into())).collect();
        let mut all = vec![headings];
        all.extend(rows);
        Self {
            sheets: vec![Sheet { name: name.into(), rows: all, has_headers: true }],
        }
    }

    /// Write the spreadsheet as XLSX bytes.
    pub fn to_xlsx_bytes(&self) -> Result<Vec<u8>, ExcelError> {
        use rust_xlsxwriter::{Format as XlsxFormat, Workbook};

        let mut workbook = Workbook::new();
        for sheet in &self.sheets {
            let worksheet = workbook.add_worksheet();
            worksheet.set_name(&sheet.name)?;
            for (r, row) in sheet.rows.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    let (r, c) = (r as u32, c as u16);
                    match cell {
                        Cell::Empty => {
                            worksheet.write_blank(r, c, &XlsxFormat::default())?;
                        }
                        Cell::Text(text) => {
                            worksheet.write_string(r, c, text)?;
                        }
                        Cell::Number(number) => {
                            worksheet.write_number(r, c, *number)?;
                        }
                        Cell::Bool(value) => {
                            worksheet.write_boolean(r, c, *value)?;
                        }
                        Cell::DateTime(serial) => {
                            worksheet.write_number(r, c, *serial)?;
                        }
                    }
                }
            }
        }
        Ok(workbook.save_to_buffer()?)
    }

    /// Escape one CSV field against formula injection (OWASP "CSV
    /// Injection"): when the value's first character after any leading
    /// spaces, tabs, or carriage returns is `=`, `+`, `-`, or `@`, prefix
    /// it with a single quote so spreadsheet apps treat it as text rather
    /// than executing it as a formula. Other values pass through unchanged.
    pub fn escape_csv_formula(value: &str) -> std::borrow::Cow<'_, str> {
        let first = value
            .chars()
            .find(|c| !matches!(c, ' ' | '\t' | '\r' | '\n'));
        match first {
            Some('=') | Some('+') | Some('-') | Some('@') => {
                std::borrow::Cow::Owned(format!("'{value}"))
            }
            _ => std::borrow::Cow::Borrowed(value),
        }
    }

    /// Write one sheet as CSV bytes (the first sheet when `sheet` is
    /// `None`). Headings are written when the sheet has them.
    pub fn to_csv_bytes(&self, sheet: Option<&str>, delimiter: u8) -> Result<Vec<u8>, ExcelError> {
        let sheet = match sheet {
            Some(name) => self.sheet(name).ok_or_else(|| ExcelError::NoSuchSheet(name.to_owned()))?,
            None => self.first_sheet().ok_or_else(|| ExcelError::NoSuchSheet("Sheet1".into()))?,
        };
        let mut writer = csv::WriterBuilder::new().delimiter(delimiter).from_writer(Vec::new());
        for row in &sheet.rows {
            // Text cells are escaped against formula injection; numeric,
            // boolean, and date cells serialize as plain values and are
            // never formulas, so they pass through untouched.
            writer.write_record(row.iter().map(|cell| match cell {
                Cell::Text(text) => Self::escape_csv_formula(text).into_owned(),
                other => other.to_string_value(),
            }))?;
        }
        writer.into_inner().map_err(|error| ExcelError::Io(error.into_error()))
    }

    /// Write one sheet as a CSV string (the first sheet when `sheet` is
    /// `None`).
    pub fn to_csv_string(&self, sheet: Option<&str>) -> Result<String, ExcelError> {
        let bytes = self.to_csv_bytes(sheet, b',')?;
        String::from_utf8(bytes).map_err(|error| ExcelError::InvalidFormat(format!("CSV is not UTF-8: {error}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_convert() {
        assert_eq!(Cell::Number(42.0).as_i64(), Some(42));
        assert_eq!(Cell::Number(42.5).as_i64(), None);
        assert_eq!(Cell::Text("42".into()).as_i64(), Some(42));
        assert_eq!(Cell::Text("yes".into()).as_bool(), Some(true));
        assert_eq!(Cell::Text("TRUE".into()).as_bool(), Some(true));
        assert_eq!(Cell::Number(1.0).as_bool(), Some(true));
        assert_eq!(Cell::Number(42.0).to_string_value(), "42");
        assert_eq!(Cell::Number(42.5).to_string_value(), "42.5");
        assert_eq!(Cell::Empty.to_string_value(), "");
        assert!(Cell::Empty.is_empty());
    }

    #[test]
    fn headings_and_data_rows() {
        let sheet = Sheet {
            name: "Users".into(),
            rows: vec![
                vec![Cell::Text("Name".into()), Cell::Text("Age".into())],
                vec![Cell::Text("Taylor".into()), Cell::Number(30.0)],
            ],
            has_headers: true,
        };
        assert_eq!(sheet.headings(), vec!["Name", "Age"]);
        assert_eq!(sheet.data_rows().len(), 1);
        let row = sheet.data().into_iter().next().unwrap();
        assert_eq!(row.string_by_heading("Name"), Some("Taylor"));
        assert_eq!(row.cell(1).and_then(Cell::as_i64), Some(30));
        assert_eq!(row.index, 1);
    }

    #[test]
    fn csv_escapes_formula_injection() {
        // SECURITY (Phase 3): cells starting with =, +, -, or @ (even
        // after leading whitespace) must not reach a CSV verbatim — a
        // spreadsheet app would execute them as formulas.
        let sheet = Spreadsheet::from_rows(
            "S",
            ["name"],
            [
                vec![Cell::Text("=2+5+cmd|' /C calc'!A0".into())],
                vec![Cell::Text("@SUM(1+1)".into())],
                vec![Cell::Text("+2+2".into())],
                vec![Cell::Text("-2+2".into())],
                vec![Cell::Text("\t=2+2".into())],
                vec![Cell::Text("  @x".into())],
                vec![Cell::Text("safe".into())],
            ],
        );
        let csv = sheet.to_csv_string(None).unwrap();
        for line in csv.lines().skip(1) {
            let first = line.chars().find(|c| !matches!(c, ' ' | '\t' | '\r'));
            if let Some(first) = first {
                assert!(
                    !matches!(first, '=' | '+' | '-' | '@'),
                    "formula cell leaked unescaped: {line:?} in {csv:?}"
                );
            }
        }
        assert!(csv.contains("'=2+5+cmd"), "formula must be quote-prefixed: {csv:?}");
        assert!(csv.contains("safe"), "{csv:?}");
    }

    #[test]
    fn csv_round_trip() {
        let original = Spreadsheet::from_rows(
            "Users",
            ["Name", "Age"],
            [vec![Cell::Text("Taylor".into()), Cell::Number(30.0)]],
        );
        let csv = original.to_csv_string(None).unwrap();
        assert!(csv.contains("Taylor"));
        let read = Spreadsheet::from_csv_bytes(csv.as_bytes(), b',', true).unwrap();
        let sheet = read.first_sheet().unwrap();
        assert_eq!(sheet.headings(), vec!["Name", "Age"]);
        assert_eq!(sheet.data_rows().len(), 1);
        assert_eq!(sheet.get(1, 0).unwrap().as_str(), Some("Taylor"));
    }

    #[test]
    fn xlsx_round_trip() {
        let original = Spreadsheet::from_rows(
            "Users",
            ["Name", "Age", "Active"],
            [
                vec![Cell::Text("Taylor".into()), Cell::Number(30.0), Cell::Bool(true)],
                vec![Cell::Text("Abigail".into()), Cell::Number(25.0), Cell::Bool(false)],
            ],
        );
        let bytes = original.to_xlsx_bytes().unwrap();
        let read = Spreadsheet::from_xlsx_bytes(&bytes, true).unwrap();
        let sheet = read.first_sheet().unwrap();
        assert_eq!(sheet.name, "Users");
        assert_eq!(sheet.row_count(), 3);
        assert_eq!(sheet.get(1, 0).unwrap().as_str(), Some("Taylor"));
        assert_eq!(sheet.get(1, 1).unwrap().as_f64(), Some(30.0));
        assert_eq!(sheet.get(1, 2).unwrap().as_bool(), Some(true));
        assert_eq!(sheet.get(2, 0).unwrap().as_str(), Some("Abigail"));
    }
}
