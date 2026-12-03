use laravel::container::Inject;
use laravel::http::{Json, Request};

use crate::search::{SearchResult, SiteSearch};

/// Search the index: `GET /search?q=rust`.
pub async fn search(
    search: Inject<SiteSearch>,
    request: Request,
) -> Json<Vec<SearchResult>> {
    let query = request
        .uri()
        .query()
        .unwrap_or("")
        .split('&')
        .find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            if key == "q" {
                Some(percent_decode(value))
            } else {
                None
            }
        })
        .unwrap_or_default();
    Json(search.search(&query))
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
                out.push(bytes[i]);
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
