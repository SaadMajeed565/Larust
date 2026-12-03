use laravel::auth::Authenticated;
use laravel::http::{Download, Json};
use laravel::prelude::*;
use rupirate_excel::{Cell, Excel, Spreadsheet};
use rupirate_pdf_to_text::Pdf as PdfText;
use rupirate_simple_excel::SimpleExcel;
use rupirate_spreadsheet_ods::Ods;
use serde_json::json;

use crate::models::User;

/// Export users as XLSX (rupirate-excel).
pub async fn users_xlsx(Authenticated(_): Authenticated<User>, excel: Inject<Excel>) -> laravel::Result<Download> {
    let users = User::query().order_by(User::id.asc()).limit(1000).get().await?;
    let rows: Vec<Vec<Cell>> = users
        .iter()
        .map(|u| {
            vec![
                Cell::Number(u.id as f64),
                Cell::Text(u.name.clone()),
                Cell::Text(u.email.clone()),
            ]
        })
        .collect();
    let sheet = Spreadsheet::from_rows("users", ["id", "name", "email"], rows);
    excel
        .download_xlsx(&sheet, "users.xlsx")
        .map_err(|e| laravel::Error::msg(e.to_string()))
}

/// Export users as CSV (rupirate-excel).
pub async fn users_csv(Authenticated(_): Authenticated<User>, excel: Inject<Excel>) -> laravel::Result<Download> {
    let users = User::query().order_by(User::id.asc()).limit(1000).get().await?;
    let rows: Vec<Vec<Cell>> = users
        .iter()
        .map(|u| vec![Cell::Number(u.id as f64), Cell::Text(u.email.clone())])
        .collect();
    let sheet = Spreadsheet::from_rows("users", ["id", "email"], rows);
    excel
        .download_csv(&sheet, "users.csv")
        .map_err(|e| laravel::Error::msg(e.to_string()))
}

/// Export users as ODS, then read it back (rupirate-spreadsheet-ods).
pub async fn users_ods(Authenticated(_): Authenticated<User>) -> laravel::Result<Json<serde_json::Value>> {
    let users = User::query().order_by(User::id.asc()).limit(100).get().await?;
    let mut rows: Vec<Vec<String>> = vec![vec!["id".into(), "name".into(), "email".into()]];
    for u in &users {
        rows.push(vec![u.id.to_string(), u.name.clone(), u.email.clone()]);
    }
    let bytes = Ods::write_bytes("users", &rows).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let sheet = Ods::read_bytes(&bytes).map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(
        json!({ "bytes": bytes.len(), "rows_read_back": sheet.rows.len() }),
    ))
}

/// SimpleExcel round-trip: write CSV, read it back (rupirate-simple-excel).
pub async fn simple_csv() -> laravel::Result<Json<serde_json::Value>> {
    let dir = std::env::temp_dir();
    // temp_dir() may point at a directory that does not exist yet (e.g. when
    // TMPDIR is set to a fresh path); create it before writing.
    std::fs::create_dir_all(&dir).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let path = dir.join("testbed-simple.csv");
    SimpleExcel::write_csv(
        &path,
        &[vec!["id".into(), "name".into()], vec!["1".into(), "Simon".into()]],
    )
    .map_err(|e| laravel::Error::msg(e.to_string()))?;
    let sheet = SimpleExcel::read_csv(&path).map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(json!({ "rows": sheet.rows.len(), "first": sheet.rows.first() })))
}

/// PDF-to-text: render an invoice PDF with dompdf, then extract its text.
pub async fn pdf_text(pdf: Inject<rupirate_dompdf::Dompdf>) -> laravel::Result<Json<serde_json::Value>> {
    let mut doc = pdf.load_html("<h1>Testbed invoice</h1><p>Total: $42.00</p>");
    let bytes = doc.render()?;
    let parsed = PdfText::from_bytes(&bytes).map_err(|e| laravel::Error::msg(e.to_string()))?;
    let text = parsed.text().map_err(|e| laravel::Error::msg(e.to_string()))?;
    Ok(Json(json!({
        "pdf_bytes": bytes.len(),
        "pages": parsed.page_count(),
        "text": text,
    })))
}
