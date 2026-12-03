//! The HTML documentation page `scramble:export --ui` writes.
//!
//! A single self-contained page that loads Scalar from a CDN and points it
//! at the exported `openapi.json` next to it. Scalar is the API-docs UI
//! Scramble PHP ships; the page is static, so the app serves it like any
//! other file (or opens it straight from disk).

/// Render the docs page for `openapi_url` (usually the file name of the
/// exported JSON, e.g. `openapi.json`) with the given page title.
pub fn docs_page(openapi_url: &str, title: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{title}</title>
</head>
<body>
  <script
    id="api-reference"
    data-url="{openapi_url}"
    data-configuration='{{"theme":"default"}}'
  ></script>
  <script src="https://cdn.jsdelivr.net/npm/@scalar/api-reference"></script>
</body>
</html>
"#,
        title = html_escape(title),
        openapi_url = html_escape(openapi_url),
    )
}

/// Escape the few characters that matter inside an HTML attribute or text.
fn html_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for char in text.chars() {
        match char {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            _ => escaped.push(char),
        }
    }
    escaped
}
