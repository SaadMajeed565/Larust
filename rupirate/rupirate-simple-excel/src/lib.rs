//! Simple spreadsheet read/write: CSV and basic XLSX.
//!
//! [`SimpleExcel`] reads a CSV or XLSX file into rows of strings and
//! writes rows back out in either format. XLSX reading uses calamine;
//! XLSX writing builds a minimal valid workbook (inline strings, one
//! sheet) with the `zip` crate. This mirrors Spatie's Simple Excel
//! package: deliberately basic, no formulas, no styling.
//!
//! ```rust
//! use rupirate_simple_excel::SimpleExcel;
//!
//! let rows = vec![
//!     vec!["name".to_string(), "age".to_string()],
//!     vec!["Ada".to_string(), "36".to_string()],
//! ];
//! SimpleExcel::write_csv("/tmp/people.csv", &rows).unwrap();
//! let back = SimpleExcel::read_csv("/tmp/people.csv").unwrap();
//! assert_eq!(back.rows, rows);
//! ```

use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::Path;
use thiserror::Error;

/// Errors that can occur while reading or writing a spreadsheet.
#[derive(Debug, Error)]
pub enum SimpleExcelError {
    /// The file could not be read.
    #[error("could not read spreadsheet {path}: {source}")]
    Unreadable {
        /// The file path.
        path: String,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The file could not be written.
    #[error("could not write spreadsheet {path}: {source}")]
    Unwritable {
        /// The file path.
        path: String,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The file extension is not one this crate supports.
    #[error("unsupported spreadsheet format for {0} (expected .csv or .xlsx)")]
    UnsupportedFormat(String),
    /// The CSV data could not be parsed.
    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),
    /// The XLSX file could not be parsed.
    #[error("XLSX error: {0}")]
    Xlsx(#[from] calamine::Error),
    /// A ZIP archive error while writing XLSX.
    #[error("XLSX write error: {0}")]
    Zip(#[from] zip::result::ZipError),
    /// A plain I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// A sheet of rows, each row a list of cell values as strings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sheet {
    /// The sheet's name (CSV files always use `"Sheet1"`).
    pub name: String,
    /// Rows of cell values.
    pub rows: Vec<Vec<String>>,
}

impl Sheet {
    /// Create a sheet from rows.
    pub fn new(name: impl Into<String>, rows: Vec<Vec<String>>) -> Self {
        Self {
            name: name.into(),
            rows,
        }
    }

    /// Interpret the first row as headers and return the remaining rows
    /// as maps from header name to cell value.
    pub fn rows_as_maps(&self) -> Vec<HashMap<String, String>> {
        let mut out = Vec::new();
        let mut rows = self.rows.iter();
        let Some(headers) = rows.next() else {
            return out;
        };
        for row in rows {
            let mut map = HashMap::new();
            for (i, header) in headers.iter().enumerate() {
                let value = row.get(i).cloned().unwrap_or_default();
                map.insert(header.clone(), value);
            }
            out.push(map);
        }
        out
    }
}

/// Simple spreadsheet I/O.
/// Escape one CSV field against formula injection (OWASP "CSV
/// Injection"): when the value's first character after any leading
/// spaces, tabs, or carriage returns is `=`, `+`, `-`, or `@`, prefix
/// it with a single quote so spreadsheet apps treat it as text rather
/// than executing it as a formula.
fn escape_csv_formula(value: &str) -> std::borrow::Cow<'_, str> {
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

pub struct SimpleExcel;

impl SimpleExcel {
    /// Read a spreadsheet, dispatching on the file extension
    /// (`.csv` or `.xlsx`).
    pub fn read(path: impl AsRef<Path>) -> Result<Sheet, SimpleExcelError> {
        let path = path.as_ref();
        match extension_of(path).as_str() {
            "csv" => Self::read_csv(path),
            "xlsx" => Self::read_xlsx(path),
            _ => Err(SimpleExcelError::UnsupportedFormat(
                path.display().to_string(),
            )),
        }
    }

    /// Write a sheet, dispatching on the file extension (`.csv` or
    /// `.xlsx`).
    pub fn write(path: impl AsRef<Path>, sheet: &Sheet) -> Result<(), SimpleExcelError> {
        let path = path.as_ref();
        match extension_of(path).as_str() {
            "csv" => Self::write_csv(path, &sheet.rows),
            "xlsx" => Self::write_xlsx(path, sheet),
            _ => Err(SimpleExcelError::UnsupportedFormat(
                path.display().to_string(),
            )),
        }
    }

    /// Read a CSV file.
    pub fn read_csv(path: impl AsRef<Path>) -> Result<Sheet, SimpleExcelError> {
        let path = path.as_ref();
        let mut reader = csv::ReaderBuilder::new()
            .has_headers(false)
            .flexible(true)
            .from_path(path)
            .map_err(|e| {
                if e.is_io_error() {
                    if let csv::ErrorKind::Io(io_err) = e.into_kind() {
                        return SimpleExcelError::Unreadable {
                            path: path.display().to_string(),
                            source: io_err,
                        };
                    }
                    unreachable!("is_io_error implies the Io kind");
                }
                SimpleExcelError::Csv(e)
            })?;
        let mut rows = Vec::new();
        for record in reader.records() {
            let record = record?;
            rows.push(record.iter().map(|s| s.to_string()).collect());
        }
        Ok(Sheet::new("Sheet1", rows))
    }

    /// Write rows to a CSV file.
    ///
    /// Cells starting with `=`, `+`, `-`, or `@` (after leading
    /// whitespace) are prefixed with a single quote so spreadsheet apps
    /// treat them as text, not formulas (CSV injection).
    pub fn write_csv(path: impl AsRef<Path>, rows: &[Vec<String>]) -> Result<(), SimpleExcelError> {
        let path = path.as_ref();
        let mut writer = csv::WriterBuilder::new()
            .flexible(true)
            .from_path(path)
            .map_err(|e| {
                if e.is_io_error() {
                    if let csv::ErrorKind::Io(io_err) = e.into_kind() {
                        return SimpleExcelError::Unwritable {
                            path: path.display().to_string(),
                            source: io_err,
                        };
                    }
                    unreachable!("is_io_error implies the Io kind");
                }
                SimpleExcelError::Csv(e)
            })?;
        for row in rows {
            let escaped: Vec<String> = row
                .iter()
                .map(|cell| escape_csv_formula(cell).into_owned())
                .collect();
            writer.write_record(&escaped)?;
        }
        writer.flush().map_err(|e| SimpleExcelError::Unwritable {
            path: path.display().to_string(),
            source: e,
        })?;
        Ok(())
    }

    /// Read the first sheet of an XLSX file.
    pub fn read_xlsx(path: impl AsRef<Path>) -> Result<Sheet, SimpleExcelError> {
        use calamine::Reader;
        let path = path.as_ref();
        let mut workbook: calamine::Xlsx<_> =
            calamine::open_workbook(path).map_err(|e: calamine::XlsxError| match e {
                calamine::XlsxError::Io(io_err) => SimpleExcelError::Unreadable {
                    path: path.display().to_string(),
                    source: io_err,
                },
                other => SimpleExcelError::Xlsx(other.into()),
            })?;
        let sheet_names = workbook.sheet_names();
        let name = sheet_names
            .first()
            .cloned()
            .unwrap_or_else(|| "Sheet1".to_string());
        let range = workbook
            .worksheet_range(&name)
            .map_err(|e| SimpleExcelError::Xlsx(e.into()))?;
        let rows: Vec<Vec<String>> = range
            .rows()
            .map(|row| row.iter().map(|cell| cell.to_string()).collect())
            .collect();
        Ok(Sheet::new(name, rows))
    }

    /// Write a sheet as a minimal XLSX workbook (one sheet, inline
    /// strings, no styling or formulas).
    pub fn write_xlsx(path: impl AsRef<Path>, sheet: &Sheet) -> Result<(), SimpleExcelError> {
        let path = path.as_ref();
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            let files: Vec<(&str, String)> = vec![
                (
                    "[Content_Types].xml",
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#.to_string(),
                ),
                (
                    "_rels/.rels",
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#.to_string(),
                ),
                (
                    "xl/workbook.xml",
                    format!(
                        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="{}" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
                        xml_escape(&sheet.name)
                    ),
                ),
                (
                    "xl/_rels/workbook.xml.rels",
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#.to_string(),
                ),
                ("xl/worksheets/sheet1.xml", sheet_xml(&sheet.rows)),
            ];
            for (name, contents) in files {
                zip.start_file(name, options)?;
                zip.write_all(contents.as_bytes())?;
            }
            zip.finish()?;
        }
        std::fs::write(path, buffer.into_inner()).map_err(|e| SimpleExcelError::Unwritable {
            path: path.display().to_string(),
            source: e,
        })?;
        Ok(())
    }
}

fn extension_of(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn column_letter(mut index: usize) -> String {
    // 0 -> A, 25 -> Z, 26 -> AA
    let mut letters = String::new();
    loop {
        letters.insert(0, (b'A' + (index % 26) as u8) as char);
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    letters
}

fn sheet_xml(rows: &[Vec<String>]) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
    );
    for (r, row) in rows.iter().enumerate() {
        xml.push_str(&format!("<row r=\"{}\">", r + 1));
        for (c, cell) in row.iter().enumerate() {
            let cell_ref = format!("{}{}", column_letter(c), r + 1);
            // Numbers are written as numbers, everything else as an
            // inline string.
            if !cell.is_empty() && cell.parse::<f64>().is_ok() {
                xml.push_str(&format!("<c r=\"{cell_ref}\"><v>{cell}</v></c>"));
            } else {
                xml.push_str(&format!(
                    "<c r=\"{cell_ref}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                    xml_escape(cell)
                ));
            }
        }
        xml.push_str("</row>");
    }
    xml.push_str("</sheetData></worksheet>");
    xml
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("rupirate-simple-excel-{name}"))
    }

    fn sample_rows() -> Vec<Vec<String>> {
        vec![
            vec!["name".to_string(), "age".to_string(), "city".to_string()],
            vec!["Ada".to_string(), "36".to_string(), "London".to_string()],
            vec![
                "Grace".to_string(),
                "28".to_string(),
                "New York".to_string(),
            ],
        ]
    }

    #[test]
    fn csv_round_trip() {
        let path = temp_path("test.csv");
        SimpleExcel::write_csv(&path, &sample_rows()).unwrap();
        let sheet = SimpleExcel::read_csv(&path).unwrap();
        assert_eq!(sheet.rows, sample_rows());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csv_handles_commas_and_quotes() {
        let path = temp_path("quotes.csv");
        let rows = vec![
            vec!["a,b".to_string(), "say \"hi\"".to_string()],
            vec!["line\nbreak".to_string(), "plain".to_string()],
        ];
        SimpleExcel::write_csv(&path, &rows).unwrap();
        let sheet = SimpleExcel::read_csv(&path).unwrap();
        assert_eq!(sheet.rows, rows);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn xlsx_round_trip() {
        let path = temp_path("test.xlsx");
        let sheet = Sheet::new("People", sample_rows());
        SimpleExcel::write_xlsx(&path, &sheet).unwrap();
        let back = SimpleExcel::read_xlsx(&path).unwrap();
        assert_eq!(back.name, "People");
        assert_eq!(back.rows, sample_rows());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn xlsx_round_trip_with_special_characters() {
        let path = temp_path("special.xlsx");
        let rows = vec![
            vec!["a & b".to_string(), "<tag>".to_string()],
            vec!["1.5".to_string(), "42".to_string()],
        ];
        SimpleExcel::write_xlsx(&path, &Sheet::new("S", rows.clone())).unwrap();
        let back = SimpleExcel::read_xlsx(&path).unwrap();
        assert_eq!(back.rows[0][0], "a & b");
        assert_eq!(back.rows[0][1], "<tag>");
        // Numbers come back as their string form.
        assert_eq!(back.rows[1][0], "1.5");
        assert_eq!(back.rows[1][1], "42");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn csv_escapes_formula_injection() {
        // SECURITY (Phase 3): same CSV-injection vector as rupirate-excel —
        // cells starting with =, +, -, or @ must be quote-prefixed.
        let path = temp_path("formula.csv");
        let rows = vec![
            vec!["=2+5+cmd|' /C calc'!A0".to_string()],
            vec!["@SUM(1+1)".to_string()],
            vec!["safe".to_string()],
        ];
        SimpleExcel::write_csv(&path, &rows).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("'=2+5+cmd"), "formula leaked: {content:?}");
        assert!(content.contains("'@SUM"), "formula leaked: {content:?}");
        assert!(content.contains("safe"), "{content:?}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn dispatch_reads_and_writes_by_extension() {
        let csv = temp_path("dispatch.csv");
        let xlsx = temp_path("dispatch.xlsx");
        SimpleExcel::write(&csv, &Sheet::new("S", sample_rows())).unwrap();
        SimpleExcel::write(&xlsx, &Sheet::new("S", sample_rows())).unwrap();
        assert_eq!(SimpleExcel::read(&csv).unwrap().rows, sample_rows());
        assert_eq!(SimpleExcel::read(&xlsx).unwrap().rows, sample_rows());
        let _ = std::fs::remove_file(&csv);
        let _ = std::fs::remove_file(&xlsx);
    }

    #[test]
    fn unsupported_format_is_an_error() {
        assert!(matches!(
            SimpleExcel::read("/tmp/file.txt").unwrap_err(),
            SimpleExcelError::UnsupportedFormat(_)
        ));
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(matches!(
            SimpleExcel::read_csv("/tmp/definitely-not-here-xyz.csv").unwrap_err(),
            SimpleExcelError::Unreadable { .. }
        ));
    }

    #[test]
    fn rows_as_maps_uses_the_first_row_as_headers() {
        let sheet = Sheet::new("S", sample_rows());
        let maps = sheet.rows_as_maps();
        assert_eq!(maps.len(), 2);
        assert_eq!(maps[0]["name"], "Ada");
        assert_eq!(maps[0]["age"], "36");
        assert_eq!(maps[1]["city"], "New York");
    }

    #[test]
    fn column_letters_are_correct() {
        assert_eq!(column_letter(0), "A");
        assert_eq!(column_letter(25), "Z");
        assert_eq!(column_letter(26), "AA");
        assert_eq!(column_letter(27), "AB");
        assert_eq!(column_letter(701), "ZZ");
        assert_eq!(column_letter(702), "AAA");
    }
}
