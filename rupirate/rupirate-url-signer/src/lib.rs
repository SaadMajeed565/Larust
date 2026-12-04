//! Signed URLs with HMAC and expiry.
//!
//! [`UrlSigner`] appends `expires` and `signature` query parameters to a
//! URL. The signature is HMAC-SHA256 over the URL (without the signature
//! itself) plus the expiry timestamp, base64url-encoded. Verification
//! rejects tampered URLs and expired ones, and is constant-time.
//!
//! ```rust
//! use rupirate_url_signer::UrlSigner;
//!
//! let signer = UrlSigner::new("my-secret-key");
//! let signed = signer.sign("https://example.com/download/report.pdf", 1893456000);
//! assert!(signer.verify(&signed).is_ok());
//!
//! let tampered = signed.replace("report.pdf", "other.pdf");
//! assert!(signer.verify(&tampered).is_err());
//! ```

use std::fmt;

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use thiserror::Error;
use url::Url;

type HmacSha256 = Hmac<Sha256>;

/// Errors that can occur when verifying a signed URL.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlSignerError {
    /// The URL is not a valid URL.
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    /// The `expires` query parameter is missing.
    #[error("signed URL is missing the expires parameter")]
    MissingExpires,
    /// The `signature` query parameter is missing.
    #[error("signed URL is missing the signature parameter")]
    MissingSignature,
    /// The `expires` value is not a valid Unix timestamp.
    #[error("expires parameter is not a valid timestamp: {0}")]
    InvalidExpires(String),
    /// The signature does not match the URL contents.
    #[error("signature does not match")]
    InvalidSignature,
    /// The URL's expiry time has passed.
    #[error("signed URL expired at {expires} (now {now})")]
    Expired {
        /// The expiry timestamp in the URL.
        expires: u64,
        /// The current Unix timestamp.
        now: u64,
    },
}

/// Signs URLs with HMAC-SHA256 and verifies them.
///
/// `Debug` is implemented by hand so the signing key is never printed:
/// a derived `Debug` would show the key bytes.
#[derive(Clone)]
pub struct UrlSigner {
    secret: Vec<u8>,
    expires_param: String,
    signature_param: String,
}

impl fmt::Debug for UrlSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UrlSigner")
            .field("secret", &"[redacted]")
            .field("expires_param", &self.expires_param)
            .field("signature_param", &self.signature_param)
            .finish()
    }
}

impl UrlSigner {
    /// Create a signer with the given secret key.
    pub fn new(secret: impl Into<Vec<u8>>) -> Self {
        Self {
            secret: secret.into(),
            expires_param: "expires".to_string(),
            signature_param: "signature".to_string(),
        }
    }

    /// Create a signer with a string secret.
    pub fn with_str_secret(secret: &str) -> Self {
        Self::new(secret.as_bytes().to_vec())
    }

    /// Change the name of the expiry query parameter (default `expires`).
    pub fn expires_param(mut self, name: impl Into<String>) -> Self {
        self.expires_param = name.into();
        self
    }

    /// Change the name of the signature query parameter (default
    /// `signature`).
    pub fn signature_param(mut self, name: impl Into<String>) -> Self {
        self.signature_param = name.into();
        self
    }

    /// Sign `url` so it is valid until the Unix timestamp `expires`.
    /// Returns the URL with `expires` and `signature` query parameters
    /// appended. Any existing signature/expires parameters are replaced.
    pub fn sign(&self, url: &str, expires: u64) -> String {
        let mut parsed = Url::parse(url).unwrap_or_else(|_| {
            // Url::parse fails for schemeless URLs; fall back to treating
            // the input as a path by signing against a dummy base and then
            // stripping it back off. Keep it simple: sign the raw string.
            Url::parse(&format!("https://__rupirate__{url}")).expect("internal dummy URL")
        });
        let dummy_base = parsed.as_str().starts_with("https://__rupirate__");
        // Remove any stale signature/expires params.
        let pairs: Vec<(String, String)> = parsed
            .query_pairs()
            .filter(|(k, _)| k != &self.expires_param && k != &self.signature_param)
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        parsed.query_pairs_mut().clear();
        for (k, v) in &pairs {
            parsed.query_pairs_mut().append_pair(k, v);
        }
        parsed
            .query_pairs_mut()
            .append_pair(&self.expires_param, &expires.to_string());
        let signature = self.signature_for(parsed.as_str(), expires);
        parsed
            .query_pairs_mut()
            .append_pair(&self.signature_param, &signature);
        let signed = parsed.to_string();
        if dummy_base {
            signed
                .strip_prefix("https://__rupirate__")
                .unwrap_or(&signed)
                .to_string()
        } else {
            signed
        }
    }

    /// Verify a signed URL. Returns the expiry timestamp on success.
    /// Fails when the URL is malformed, a parameter is missing, the
    /// signature does not match, or the URL has expired.
    pub fn verify(&self, url: &str) -> Result<u64, UrlSignerError> {
        let parsed = Url::parse(url).map_err(|e| UrlSignerError::InvalidUrl(e.to_string()))?;
        let mut expires: Option<u64> = None;
        let mut signature: Option<String> = None;
        for (k, v) in parsed.query_pairs() {
            if k == self.expires_param {
                expires = Some(
                    v.parse::<u64>()
                        .map_err(|_| UrlSignerError::InvalidExpires(v.into_owned()))?,
                );
            } else if k == self.signature_param {
                signature = Some(v.into_owned());
            }
        }
        let expires = expires.ok_or(UrlSignerError::MissingExpires)?;
        let signature = signature.ok_or(UrlSignerError::MissingSignature)?;

        // Rebuild the URL exactly as it was when signed: same pairs
        // minus the signature, with expires present.
        let mut unsigned = parsed.clone();
        let pairs: Vec<(String, String)> = unsigned
            .query_pairs()
            .filter(|(k, _)| k != &self.signature_param)
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        unsigned.query_pairs_mut().clear();
        for (k, v) in &pairs {
            unsigned.query_pairs_mut().append_pair(k, v);
        }
        let expected = self.signature_for(unsigned.as_str(), expires);
        if !constant_time_eq(expected.as_bytes(), signature.as_bytes()) {
            return Err(UrlSignerError::InvalidSignature);
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if now > expires {
            return Err(UrlSignerError::Expired { expires, now });
        }
        Ok(expires)
    }

    /// Is `url` a valid, unexpired signed URL?
    pub fn is_valid(&self, url: &str) -> bool {
        self.verify(url).is_ok()
    }

    fn signature_for(&self, url_without_signature: &str, expires: u64) -> String {
        let mut mac =
            HmacSha256::new_from_slice(&self.secret).expect("HMAC accepts any key length");
        mac.update(url_without_signature.as_bytes());
        mac.update(b"|");
        mac.update(expires.to_string().as_bytes());
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    }
}

/// Constant-time byte comparison, so signature checks do not leak timing.
/// Delegates to the `subtle` crate, which returns `false` on a length
/// mismatch — the same behavior as the old hand-rolled copy.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.ct_eq(b).unwrap_u8() == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signer() -> UrlSigner {
        UrlSigner::new("test-secret")
    }

    #[test]
    fn sign_and_verify_round_trip() {
        let signed = signer().sign("https://example.com/file.pdf", 4_000_000_000);
        assert!(signed.contains("expires=4000000000"));
        assert!(signed.contains("signature="));
        let expires = signer().verify(&signed).unwrap();
        assert_eq!(expires, 4_000_000_000);
    }

    #[test]
    fn tampered_path_fails_verification() {
        let signed = signer().sign("https://example.com/report.pdf", 4_000_000_000);
        let tampered = signed.replace("report.pdf", "other.pdf");
        assert_eq!(
            signer().verify(&tampered).unwrap_err(),
            UrlSignerError::InvalidSignature
        );
    }

    #[test]
    fn tampered_expiry_fails_verification() {
        let signed = signer().sign("https://example.com/report.pdf", 4_000_000_000);
        let tampered = signed.replace("4000000000", "4000000001");
        assert_eq!(
            signer().verify(&tampered).unwrap_err(),
            UrlSignerError::InvalidSignature
        );
    }

    #[test]
    fn expired_url_is_rejected() {
        let signed = signer().sign("https://example.com/report.pdf", 1);
        assert!(matches!(
            signer().verify(&signed).unwrap_err(),
            UrlSignerError::Expired { .. }
        ));
    }

    #[test]
    fn missing_params_are_errors() {
        assert_eq!(
            signer().verify("https://example.com/x").unwrap_err(),
            UrlSignerError::MissingExpires
        );
        let signed = signer().sign("https://example.com/x", 4_000_000_000);
        let no_sig = signed.split("&signature=").next().unwrap().to_string();
        assert_eq!(
            signer().verify(&no_sig).unwrap_err(),
            UrlSignerError::MissingSignature
        );
    }

    #[test]
    fn wrong_secret_fails_verification() {
        let signed = signer().sign("https://example.com/x", 4_000_000_000);
        let other = UrlSigner::new("different-secret");
        assert_eq!(
            other.verify(&signed).unwrap_err(),
            UrlSignerError::InvalidSignature
        );
    }

    #[test]
    fn existing_query_params_are_preserved() {
        let signed = signer().sign("https://example.com/x?foo=bar&n=1", 4_000_000_000);
        assert!(signed.contains("foo=bar"));
        assert!(signed.contains("n=1"));
        assert!(signer().verify(&signed).is_ok());
    }

    #[test]
    fn custom_param_names_work() {
        let signer = UrlSigner::new("s")
            .expires_param("exp")
            .signature_param("sig");
        let signed = signer.sign("https://example.com/x", 4_000_000_000);
        assert!(signed.contains("exp=4000000000"));
        assert!(signed.contains("sig="));
        assert!(signer.verify(&signed).is_ok());
    }

    #[test]
    fn is_valid_matches_verify() {
        let signed = signer().sign("https://example.com/x", 4_000_000_000);
        assert!(signer().is_valid(&signed));
        assert!(!signer().is_valid("https://example.com/x"));
    }

    #[test]
    fn signature_comparison_is_constant_time_and_full_length() {
        // The `subtle`-backed comparison must behave like the old
        // hand-rolled copy: equal inputs match, any differing byte
        // (first or last) rejects, and a length mismatch rejects.
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(constant_time_eq(b"", b""));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"xbc"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
        assert!(!constant_time_eq(b"", b"a"));
    }

    #[test]
    fn tampering_with_any_part_fails() {
        // SECURITY (Phase 3 regression): every part of the URL is
        // covered by the signature — path, query values, expiry, and
        // the signature itself.
        let signed = signer().sign("https://example.com/x?foo=bar&n=1", 4_000_000_000);
        assert!(signer().verify(&signed).is_ok());
        assert!(signer().verify(&signed.replace("/x?", "/y?")).is_err());
        assert!(signer().verify(&signed.replace("foo=bar", "foo=baz")).is_err());
        assert!(signer().verify(&signed.replace("n=1", "n=2")).is_err());
        assert!(signer().verify(&format!("{signed}&extra=1")).is_err());
        assert!(signer()
            .verify(&signed.replace("4000000000", "4000000001"))
            .is_err());
        // Reordering query params changes the signed string.
        let reordered = signed.replace("foo=bar&n=1", "n=1&foo=bar");
        assert_ne!(signed, reordered);
        assert!(signer().verify(&reordered).is_err());
        // An expired URL is rejected as expired, not as a bad signature.
        let old = signer().sign("https://example.com/x", 1);
        assert!(matches!(
            signer().verify(&old).unwrap_err(),
            UrlSignerError::Expired { .. }
        ));
    }
}
