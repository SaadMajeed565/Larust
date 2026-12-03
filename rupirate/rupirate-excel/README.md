# rupirate-excel

Spreadsheet import/export for Laravel Rust — the
[maatwebsite/excel](https://github.com/SpartnerNL/Laravel-Excel) idea,
in Rust. Read and write CSV and XLSX, import in chunks, and map rows
to your own types.

## Install

```toml
[dependencies]
rupirate-excel = { path = "../rupirate/rupirate-excel" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


Register the provider in `src/app.rs`:

```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_excel::ExcelServiceProvider);
})
```

## Usage

### Export

```rust
use laravel::container::Inject;
use rupirate_excel::{Cell, Excel, Spreadsheet};

pub async fn export(excel: Inject<Excel>) -> laravel::Result<laravel::http::Download> {
    let sheet = Spreadsheet::from_rows(
        "Users",
        ["Name", "Age"],
        [vec![Cell::Text("Taylor".into()), Cell::Number(30.0)]],
    );
    Ok(excel.download_xlsx(&sheet, "users.xlsx")?)
}
```

`download_csv` works the same way. Or take the bytes yourself with
`write_xlsx` / `write_csv`.

### Import

```rust
use rupirate_excel::{Excel, FromExcelRow, Row};

// Map rows to your own type.
struct User { name: String, age: i64 }

impl FromExcelRow for User {
    fn from_row(row: Row<'_>) -> Result<Self, rupirate_excel::ExcelError> {
        Ok(Self {
            name: row.string_by_heading("Name").unwrap_or("").to_owned(),
            age: row.by_heading("Age").and_then(|c| c.as_i64()).unwrap_or(0),
        })
    }
}

// Read the whole file at once:
let spreadsheet = excel.read_xlsx(&bytes)?;
let users: Vec<User> = excel.rows_as(spreadsheet.first_sheet().unwrap())?;

// ...or in chunks, so a big file never holds every row in memory:
let total = excel.import_xlsx_in_chunks(&bytes, None, |rows| {
    for row in rows {
        let name = row.by_heading("Name").and_then(|c| c.as_str());
        // ... store the row ...
    }
    Ok(())
})?;
```

`import_csv_in_chunks` streams CSV records; XLSX files are fully parsed
before chunking starts (chunking bounds what your callback holds at once,
not the parse). The chunk size defaults to `EXCEL_CHUNK_SIZE` (1000) and
can be overridden per import.

`read` guesses the format from the file extension (`xlsx` / `csv`).

### Rows and cells

- `Sheet::headings()` — the first row, stringified. `Sheet::data()` —
  the data rows as `Row`s with headings attached.
- `Row::cell(i)`, `Row::by_heading("Name")`, `Row::string(i)`,
  `Row::string_by_heading("Name")`.
- `Cell` is `Empty | Text(String) | Number(f64) | Bool(bool) |
  DateTime(f64)` — dates stay as Excel serial numbers so nothing is
  lost. Converters: `as_str`, `to_string_value`, `as_f64`, `as_i64`,
  `as_bool`.

### Typed export

Implement `ToExcelRow` for a type (`headings()` + `to_row()`), then:

```rust
let sheet = rupirate_excel::excel::from_typed_rows("Users", &users);
```

## Config

| Setting | Env | Default |
|---|---|---|
| `chunk_size` | `EXCEL_CHUNK_SIZE` | `1000` |
| `delimiter` | `EXCEL_CSV_DELIMITER` | `,` |
| `has_headers` | `EXCEL_CSV_HAS_HEADERS` | `true` |
| `xlsx_has_headers` | `EXCEL_XLSX_HAS_HEADERS` | `true` |

When a file has no header row, set the matching flag to `false` and read
columns by index (`row.cell(0)`).
