//! Small helpers shared by the HTTP drivers: response handling and URL
//! encoding, in the shape of the framework's own search engines.

use laravel::http::client::{Error as HttpError, Response};

/// The response, or an error for any non-2xx status.
pub fn successful(response: Result<Response, HttpError>) -> laravel::Result<Response> {
    Ok(response?.ensure_successful()?)
}

/// The response, or `None` for a 404, which means the index doesn't exist.
pub fn found(response: Result<Response, HttpError>) -> laravel::Result<Option<Response>> {
    match response {
        Ok(response) if response.status() == 404 => Ok(None),
        Ok(response) => Ok(Some(response.ensure_successful()?)),
        Err(error) => Err(error.into()),
    }
}

/// Percent-encode one URL path segment, as the framework's engines do for
/// index names.
pub fn segment(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_encodes_special_characters() {
        assert_eq!(segment("my index/name"), "my%20index%2Fname");
        assert_eq!(segment("posts"), "posts");
    }
}
