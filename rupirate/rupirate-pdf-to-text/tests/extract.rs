use rupirate_pdf_to_text::{extract_text, Pdf, PdfToTextError};

#[test]
fn non_pdf_bytes_are_rejected() {
    assert!(matches!(
        Pdf::from_bytes(b"hello, not a pdf").unwrap_err(),
        PdfToTextError::InvalidPdf(_)
    ));
}

#[test]
fn missing_file_is_rejected() {
    assert!(matches!(
        extract_text("/tmp/no-such-pdf-xyz.pdf").unwrap_err(),
        PdfToTextError::Unreadable { .. }
    ));
}
