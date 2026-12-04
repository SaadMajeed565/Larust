//! ODS spreadsheet read/write.
//!
//! [`Ods`] reads and writes OpenDocument Spreadsheet (`.ods`) files —
//! the format used by LibreOffice Calc. Files are ZIP archives whose
//! `content.xml` holds the tables; this crate reads that XML with
//! quick-xml and writes a minimal valid ODS document with the `zip`
//! crate. One sheet, string and numeric cells, no formulas or styling.
//!
//! ```rust
//! use rupirate_spreadsheet_ods::Ods;
//!
//! let rows = vec![
//!     vec!["name".to_string(), "age".to_string()],
//!     vec!["Ada".to_string(), "36".to_string()],
//! ];
//! Ods::write("/tmp/people.ods", "People", &rows).unwrap();
//! let sheet = Ods::read("/tmp/people.ods").unwrap();
//! assert_eq!(sheet.rows, rows);
//! ```

use std::io::{Cursor, Read, Write};
use std::path::Path;
use thiserror::Error;

/// Errors that can occur while reading or writing an ODS file.
#[derive(Debug, Error)]
pub enum OdsError {
    /// The file could not be read.
    #[error("could not read ODS file {path}: {source}")]
    Unreadable {
        /// The file path.
        path: String,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The file could not be written.
    #[error("could not write ODS file {path}: {source}")]
    Unwritable {
        /// The file path.
        path: String,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The file is not a valid ODS archive.
    #[error("invalid ODS file: {0}")]
    Invalid(String),
    /// A ZIP archive error.
    #[error("ZIP error: {0}")]
    Zip(#[from] zip::result::ZipError),
    /// An XML error while parsing `content.xml`.
    #[error("XML error: {0}")]
    Xml(#[from] quick_xml::Error),
    /// A plain I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// A sheet of rows, each row a list of cell values as strings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sheet {
    /// The sheet's name.
    pub name: String,
    /// Rows of cell values.
    pub rows: Vec<Vec<String>>,
}

/// ODS spreadsheet I/O.
pub struct Ods;

/// Maximum decompressed size of `content.xml` accepted when reading
/// (32 MiB). A larger entry is rejected without being fully read: a
/// small archive can expand to gigabytes (zip bomb), and parsing that
/// much XML would exhaust memory.
pub const MAX_CONTENT_XML_BYTES: usize = 32 * 1024 * 1024;

/// Maximum number of rows accepted in a sheet (1,048,576, the standard
/// Excel/ODS row ceiling). A sheet with more rows is rejected.
pub const MAX_ROWS: usize = 1_048_576;

impl Ods {
    /// Read the first sheet of an ODS file.
    pub fn read(path: impl AsRef<Path>) -> Result<Sheet, OdsError> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|e| OdsError::Unreadable {
            path: path.display().to_string(),
            source: e,
        })?;
        Self::read_bytes(&bytes)
    }

    /// Read the first sheet from ODS bytes in memory.
    pub fn read_bytes(bytes: &[u8]) -> Result<Sheet, OdsError> {
        let cursor = Cursor::new(bytes);
        let mut archive = zip::ZipArchive::new(cursor)
            .map_err(|e| OdsError::Invalid(format!("not a ZIP archive: {e}")))?;
        let content = archive
            .by_name("content.xml")
            .map_err(|_| OdsError::Invalid("missing content.xml".to_string()))?;
        // Read through a capped reader so a zip bomb cannot expand
        // unboundedly into memory: stop one byte past the cap and
        // reject when the entry is larger.
        let mut xml = String::new();
        content
            .take((MAX_CONTENT_XML_BYTES + 1) as u64)
            .read_to_string(&mut xml)?;
        if xml.len() > MAX_CONTENT_XML_BYTES {
            return Err(OdsError::Invalid(format!(
                "content.xml exceeds the {MAX_CONTENT_XML_BYTES} byte limit"
            )));
        }
        parse_content_xml(&xml)
    }

    /// Write rows as a single-sheet ODS file.
    pub fn write(
        path: impl AsRef<Path>,
        sheet_name: &str,
        rows: &[Vec<String>],
    ) -> Result<(), OdsError> {
        let path = path.as_ref();
        let bytes = Self::write_bytes(sheet_name, rows)?;
        std::fs::write(path, bytes).map_err(|e| OdsError::Unwritable {
            path: path.display().to_string(),
            source: e,
        })?;
        Ok(())
    }

    /// Build ODS bytes in memory.
    pub fn write_bytes(sheet_name: &str, rows: &[Vec<String>]) -> Result<Vec<u8>, OdsError> {
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            // The mimetype entry must be first and stored (uncompressed)
            // per the ODF spec.
            let stored = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file("mimetype", stored)?;
            zip.write_all(b"application/vnd.oasis.opendocument.spreadsheet")?;
            let deflated = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("content.xml", deflated)?;
            zip.write_all(build_content_xml(sheet_name, rows).as_bytes())?;
            zip.start_file("META-INF/manifest.xml", deflated)?;
            zip.write_all(MANIFEST_XML.as_bytes())?;
            zip.finish()?;
        }
        Ok(buffer.into_inner())
    }
}

const MANIFEST_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.2">
 <manifest:file-entry manifest:full-path="/" manifest:version="1.2" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/>
 <manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
</manifest:manifest>"#;

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn build_content_xml(sheet_name: &str, rows: &[Vec<String>]) -> String {
    let mut xml = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2">
<office:body><office:spreadsheet><table:table table:name=""#,
    );
    xml.push_str(&xml_escape(sheet_name));
    xml.push_str("\">");
    for row in rows {
        xml.push_str("<table:table-row>");
        for cell in row {
            if !cell.is_empty() && cell.parse::<f64>().is_ok() {
                xml.push_str(&format!(
                    "<table:table-cell office:value-type=\"float\" office:value=\"{cell}\"><text:p>{cell}</text:p></table:table-cell>"
                ));
            } else {
                xml.push_str(&format!(
                    "<table:table-cell office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>",
                    xml_escape(cell)
                ));
            }
        }
        xml.push_str("</table:table-row>");
    }
    xml.push_str(
        "</table:table></office:spreadsheet></office:body></office:document-content>",
    );
    xml
}

/// Resolve an XML entity reference (the name after `&`, before `;`)
/// to the character it stands for. Unknown entities become empty.
fn resolve_entity(name: &str) -> String {
    match name {
        "amp" => "&".to_string(),
        "lt" => "<".to_string(),
        "gt" => ">".to_string(),
        "quot" => "\"".to_string(),
        "apos" => "'".to_string(),
        _ => {
            let digits = name.strip_prefix('#').unwrap_or(name);
            let (digits, radix) = match digits.strip_prefix('x').or_else(|| digits.strip_prefix('X')) {
                Some(hex) => (hex, 16),
                None => (digits, 10),
            };
            if name.starts_with('#') {
                u32::from_str_radix(digits, radix)
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_default()
            } else {
                String::new()
            }
        }
    }
}

/// Parse `content.xml` into the first sheet's rows.
fn parse_content_xml(xml: &str) -> Result<Sheet, OdsError> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut sheet_name = "Sheet1".to_string();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Option<Vec<String>> = None;
    // (cell text, whether it came from an office:value attribute)
    let mut current_cell: Option<(String, bool)> = None;
    let mut current_cell_repeat: usize = 1;
    let mut in_table = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let local = e.name().local_name();
                match local.as_ref() {
                    "table" => {
                        if !in_table {
                            in_table = true;
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == "name" {
                                    sheet_name = attr
                                        .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                        .map(|v| v.into_owned())
                                        .unwrap_or_else(|_| "Sheet1".to_string());
                                }
                            }
                        }
                    }
                    "table-row" if in_table => {
                        current_row = Some(Vec::new());
                    }
                    "table-cell" if current_row.is_some() => {
                        let mut text = String::new();
                        let mut has_value = false;
                        let mut repeat = 1usize;
                        for attr in e.attributes().flatten() {
                            let key = attr.key.local_name();
                            if key.as_ref() == "value" {
                                text = attr
                                    .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                    .map(|v| v.into_owned())
                                    .unwrap_or_default();
                                has_value = true;
                            } else if key.as_ref() == "number-columns-repeated" {
                                repeat = attr
                                    .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                    .ok()
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(1);
                            }
                        }
                        current_cell = Some((text, has_value));
                        current_cell_repeat = repeat;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                let local = e.name().local_name();
                match local.as_ref() {
                    // An empty row element is a row with no cells.
                    "table-row" if in_table => {
                        if rows.len() >= MAX_ROWS {
                            return Err(OdsError::Invalid("sheet has too many rows".to_string()));
                        }
                        rows.push(Vec::new());
                    }
                    // An empty cell element is an empty cell.
                    "table-cell" if current_row.is_some() => {
                        let mut repeat = 1usize;
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == "number-columns-repeated" {
                                repeat = attr
                                    .normalized_value(quick_xml::XmlVersion::Explicit1_0)
                                    .ok()
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(1);
                            }
                        }
                        if let Some(row) = current_row.as_mut() {
                            for _ in 0..repeat {
                                row.push(String::new());
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(e)) => {
                // Text inside <text:p> is the cell's content — unless the
                // cell already got its value from office:value (numeric
                // cells repeat the value as text; don't double it).
                if let Some((cell, has_value)) = current_cell.as_mut() {
                    if !*has_value {
                        let text = e.into_inner().into_owned();
                        cell.push_str(&text);
                    }
                }
            }
            Ok(Event::GeneralRef(e)) => {
                // quick-xml delivers `&amp;` etc. as separate events.
                if let Some((cell, has_value)) = current_cell.as_mut() {
                    if !*has_value {
                        cell.push_str(&resolve_entity(&e.into_inner()));
                    }
                }
            }
            Ok(Event::End(e)) => {
                let local = e.name().local_name();
                match local.as_ref() {
                    "table-cell" => {
                        if let (Some(row), Some((cell, _))) =
                            (current_row.as_mut(), current_cell.take())
                        {
                            for _ in 0..current_cell_repeat {
                                row.push(cell.clone());
                            }
                            current_cell_repeat = 1;
                        }
                    }
                    "table-row" => {
                        if let Some(row) = current_row.take() {
                            rows.push(row);
                        }
                    }
                    "table" => {
                        // The table is done; nothing after this reads
                        // `in_table`, so just leave the loop.
                        break;
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(OdsError::Xml(e)),
            _ => {}
        }
        buf.clear();
    }

    // Drop trailing empty rows (spreadsheets often pad with them).
    while rows.last().is_some_and(|r| r.iter().all(|c| c.is_empty())) {
        rows.pop();
    }
    Ok(Sheet {
        name: sheet_name,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_rows() -> Vec<Vec<String>> {
        vec![
            vec!["name".to_string(), "age".to_string()],
            vec!["Ada".to_string(), "36".to_string()],
            vec!["Grace".to_string(), "28".to_string()],
        ]
    }

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("rupirate-ods-{name}"))
    }

    #[test]
    fn ods_round_trip() {
        let path = temp_path("test.ods");
        Ods::write(&path, "People", &sample_rows()).unwrap();
        let sheet = Ods::read(&path).unwrap();
        assert_eq!(sheet.name, "People");
        assert_eq!(sheet.rows, sample_rows());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn ods_round_trip_in_memory() {
        let bytes = Ods::write_bytes("Data", &sample_rows()).unwrap();
        // The mimetype entry must be first and stored.
        let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).unwrap();
        assert_eq!(archive.by_index(0).unwrap().name().unwrap(), "mimetype");
        let sheet = Ods::read_bytes(&bytes).unwrap();
        assert_eq!(sheet.rows, sample_rows());
    }

    #[test]
    fn ods_handles_special_characters_and_numbers() {
        let rows = vec![
            vec!["a & b".to_string(), "<tag>".to_string()],
            vec!["1.5".to_string(), "42".to_string()],
            vec!["".to_string(), "empty-first".to_string()],
        ];
        let bytes = Ods::write_bytes("S", &rows).unwrap();
        let sheet = Ods::read_bytes(&bytes).unwrap();
        assert_eq!(sheet.rows[0][0], "a & b");
        assert_eq!(sheet.rows[0][1], "<tag>");
        assert_eq!(sheet.rows[1][0], "1.5");
        assert_eq!(sheet.rows[1][1], "42");
        assert_eq!(sheet.rows[2][0], "");
        assert_eq!(sheet.rows[2][1], "empty-first");
    }

    #[test]
    fn oversized_content_xml_is_rejected_not_decompressed() {
        // SECURITY (Phase 3): a zip bomb — a tiny archive whose
        // content.xml expands past the cap — must be rejected without
        // decompressing the whole thing into memory (decompression bomb
        // / OOM via quick-xml on the expanded XML).
        let cell = "<table:table-cell><text:p>aaaaaaaaaaaaaaaaaaaa</text:p></table:table-cell>";
        let row = format!("<table:table-row>{cell}</table:table-row>");
        let mut xml = String::from(
            r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2"><office:body><office:spreadsheet><table:table table:name="S">"#,
        );
        while xml.len() < 33 * 1024 * 1024 {
            xml.push_str(&row);
        }
        xml.push_str("</table:table></office:spreadsheet></office:body></office:document-content>");
        assert!(xml.len() > 32 * 1024 * 1024, "fixture must exceed the cap");
        let mut buffer = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("content.xml", options).unwrap();
            zip.write_all(xml.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        let bomb = buffer.into_inner();
        assert!(bomb.len() < 1024 * 1024, "fixture must compress small");
        let err = Ods::read_bytes(&bomb).unwrap_err();
        assert!(
            matches!(err, OdsError::Invalid(_)),
            "oversized content.xml must be Invalid, got {err:?}"
        );
    }

    #[test]
    fn repeated_columns_expand() {
        // A hand-built content.xml with a repeated empty cell.
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.2">
<office:body><office:spreadsheet><table:table table:name="T">
<table:table-row><table:table-cell office:value-type="string"><text:p>x</text:p></table:table-cell><table:table-cell table:number-columns-repeated="3" office:value-type="string"><text:p></text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>y</text:p></table:table-cell></table:table-row>
</table:table></office:spreadsheet></office:body></office:document-content>"#;
        let sheet = parse_content_xml(xml).unwrap();
        assert_eq!(
            sheet.rows,
            vec![vec![
                "x".to_string(),
                "".to_string(),
                "".to_string(),
                "".to_string(),
                "y".to_string()
            ]]
        );
    }

    #[test]
    fn invalid_bytes_are_an_error() {
        assert!(matches!(
            Ods::read_bytes(b"not a zip file").unwrap_err(),
            OdsError::Invalid(_)
        ));
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(matches!(
            Ods::read("/tmp/definitely-not-an-ods-xyz.ods").unwrap_err(),
            OdsError::Unreadable { .. }
        ));
    }
}
