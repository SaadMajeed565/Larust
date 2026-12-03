# Changelog

## 0.1.0 — 2026-12-02

- Initial release.
- CSV + XLSX read/write (`calamine` for reading, `rust_xlsxwriter`
  for writing, `csv` for CSV).
- `Spreadsheet` / `Sheet` / `Row` / `Cell` model, framework-free and
  unit-tested; dates kept as Excel serials.
- `FromExcelRow` / `ToExcelRow` traits for typed row mapping, with
  `rows_as` and `from_typed_rows` helpers.
- Chunked imports: `import_xlsx_in_chunks`, `import_csv_in_chunks`
  (CSV streams; XLSX parses fully, then chunks).
- `Excel` service with `download_xlsx` / `download_csv` for handlers.
