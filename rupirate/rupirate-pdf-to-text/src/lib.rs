//! Extract plain text from PDF files.
//!
//! [`Pdf::from_path`] loads a PDF and [`Pdf::text`] returns the text of
//! every page, in reading order, using lopdf's content-stream text
//! extraction. Encrypted PDFs and PDFs whose text is stored as images
//! (scanned pages) cannot be read — those return an error or empty text,
//! never garbage.
//!
//! ```rust
//! use rupirate_pdf_to_text::Pdf;
//!
//! // let pdf = Pdf::from_path("document.pdf").unwrap();
//! // println!("{}", pdf.text().unwrap());
//! ```

use std::path::Path;
use thiserror::Error;

/// Errors that can occur while reading a PDF.
#[derive(Debug, Error)]
pub enum PdfToTextError {
    /// The file could not be read.
    #[error("could not read PDF {path}: {source}")]
    Unreadable {
        /// The PDF path.
        path: String,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The file is not a valid PDF, or lopdf could not parse it.
    #[error("could not parse PDF: {0}")]
    InvalidPdf(#[from] lopdf::Error),
}

/// A loaded PDF document.
#[derive(Debug)]
pub struct Pdf {
    document: lopdf::Document,
}

impl Pdf {
    /// Load a PDF from a file.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, PdfToTextError> {
        let path = path.as_ref();
        let document = lopdf::Document::load(path).map_err(|e| match e {
            lopdf::Error::IO(io_err) => PdfToTextError::Unreadable {
                path: path.display().to_string(),
                source: io_err,
            },
            other => PdfToTextError::InvalidPdf(other),
        })?;
        Ok(Self { document })
    }

    /// Load a PDF from bytes in memory.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, PdfToTextError> {
        let document = lopdf::Document::load_mem(bytes)?;
        Ok(Self { document })
    }

    /// Number of pages in the document.
    pub fn page_count(&self) -> usize {
        self.document.get_pages().len()
    }

    /// The text of every page, joined with newlines, in page order.
    /// Pages with no extractable text contribute an empty line.
    pub fn text(&self) -> Result<String, PdfToTextError> {
        let pages: Vec<u32> = self.document.get_pages().keys().copied().collect();
        self.text_of_pages(&pages)
    }

    /// The text of the given pages (1-based page numbers), in the order
    /// given. Unknown page numbers are skipped.
    pub fn text_of_pages(&self, pages: &[u32]) -> Result<String, PdfToTextError> {
        let known: std::collections::HashSet<u32> =
            self.document.get_pages().keys().copied().collect();
        let wanted: Vec<u32> = pages
            .iter()
            .copied()
            .filter(|p| known.contains(p))
            .collect();
        let text = self.document.extract_text(&wanted)?;
        Ok(text)
    }

    /// The text of a single page (1-based).
    pub fn text_of_page(&self, page: u32) -> Result<String, PdfToTextError> {
        self.text_of_pages(&[page])
    }
}

/// Convenience: extract the text of a PDF file in one call.
pub fn extract_text(path: impl AsRef<Path>) -> Result<String, PdfToTextError> {
    Pdf::from_path(path)?.text()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal one-page PDF containing `text` as a literal
    /// string in a content stream. Offsets are computed, not guessed.
    fn minimal_pdf(text: &str) -> Vec<u8> {
        let mut pdf = Vec::new();
        let mut offsets: Vec<usize> = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        // 1: catalog
        offsets.push(pdf.len());
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        // 2: pages
        offsets.push(pdf.len());
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        // 3: page
        offsets.push(pdf.len());
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n",
        );
        // 4: content stream
        let stream = format!(
            "BT /F1 24 Tf 100 700 Td ({}) Tj ET\n",
            escape_pdf_string(text)
        );
        offsets.push(pdf.len());
        pdf.extend_from_slice(
            format!(
                "4 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
                stream.len(),
                stream
            )
            .as_bytes(),
        );
        // 5: font
        offsets.push(pdf.len());
        pdf.extend_from_slice(
            b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
        );
        // xref
        let xref_pos = pdf.len();
        pdf.extend_from_slice("xref\n0 6\n0000000000 65535 f \n".to_string().as_bytes());
        for off in &offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n")
                .as_bytes(),
        );
        pdf
    }

    fn escape_pdf_string(s: &str) -> String {
        s.replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)")
    }

    #[test]
    fn extracts_text_from_a_minimal_pdf() {
        let bytes = minimal_pdf("Hello, PDF world!");
        let pdf = Pdf::from_bytes(&bytes).unwrap();
        assert_eq!(pdf.page_count(), 1);
        let text = pdf.text().unwrap();
        assert!(
            text.contains("Hello, PDF world!"),
            "extracted text was: {text:?}"
        );
    }

    #[test]
    fn single_page_extraction() {
        let bytes = minimal_pdf("Only page");
        let pdf = Pdf::from_bytes(&bytes).unwrap();
        assert!(pdf.text_of_page(1).unwrap().contains("Only page"));
        // Unknown page numbers are skipped, not errors.
        assert_eq!(pdf.text_of_page(99).unwrap(), "");
    }

    #[test]
    fn invalid_bytes_are_an_error() {
        assert!(matches!(
            Pdf::from_bytes(b"this is not a pdf").unwrap_err(),
            PdfToTextError::InvalidPdf(_)
        ));
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(matches!(
            Pdf::from_path("/tmp/definitely-not-a-pdf-xyz.pdf").unwrap_err(),
            PdfToTextError::Unreadable { .. }
        ));
    }

    #[test]
    fn extract_text_convenience_reads_a_file() {
        let path = std::env::temp_dir().join("rupirate-pdf-test.pdf");
        std::fs::write(&path, minimal_pdf("From disk")).unwrap();
        let text = extract_text(&path).unwrap();
        assert!(text.contains("From disk"));
        let _ = std::fs::remove_file(&path);
    }
}
