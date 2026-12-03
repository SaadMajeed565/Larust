//! The honeypot: a hidden field bots fill in, plus a signed timestamp
//! that rejects submissions faster than a human could type.

use std::collections::HashMap;
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::config::HoneypotConfig;

type HmacSha256 = Hmac<Sha256>;

/// Why a submission looks like spam.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoneypotError {
    /// The honeypot field was filled in.
    Filled,
    /// The signed time field is missing.
    MissingToken,
    /// The time token doesn't verify, or is from the future.
    InvalidToken,
    /// Submitted faster than a human could.
    TooFast {
        waited_seconds: u64,
        min_seconds: u64,
    },
    /// The form is older than the allowed maximum age.
    Expired { age_seconds: u64, max_seconds: u64 },
}

impl fmt::Display for HoneypotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Filled => write!(f, "The honeypot field was filled in."),
            Self::MissingToken => write!(f, "The honeypot time field is missing."),
            Self::InvalidToken => write!(f, "The honeypot time token is invalid."),
            Self::TooFast {
                waited_seconds,
                min_seconds,
            } => write!(
                f,
                "Form submitted after {waited_seconds}s, faster than the minimum {min_seconds}s."
            ),
            Self::Expired {
                age_seconds,
                max_seconds,
            } => write!(
                f,
                "Form is {age_seconds}s old, older than the maximum {max_seconds}s."
            ),
        }
    }
}

impl std::error::Error for HoneypotError {}

/// Spam protection for forms, in the shape of Spatie Honeypot: render a
/// hidden field plus a signed timestamp into the form, then validate the
/// submission — the field must stay empty and enough time must have
/// passed since the form was rendered.
pub struct Honeypot {
    enabled: bool,
    field: String,
    time_field: String,
    min_seconds: u64,
    max_seconds: u64,
    secret: Vec<u8>,
}

impl Honeypot {
    pub fn new(config: &HoneypotConfig) -> Self {
        let secret = if config.secret.is_empty() {
            // Random per-process secret: good enough for a single server
            // that sets no secret; set HONEYPOT_SECRET in production.
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            format!("rupirate-honeypot-{now}-{}", std::process::id()).into_bytes()
        } else {
            config.secret.clone().into_bytes()
        };
        Self {
            enabled: config.enabled,
            field: config.field.clone(),
            time_field: config.time_field.clone(),
            min_seconds: config.min_seconds,
            max_seconds: config.max_seconds,
            secret,
        }
    }

    /// Test helper: a honeypot with an explicit secret.
    pub fn with_secret(config: &HoneypotConfig, secret: impl Into<Vec<u8>>) -> Self {
        let mut honeypot = Self::new(config);
        honeypot.secret = secret.into();
        honeypot
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn field(&self) -> &str {
        &self.field
    }

    pub fn time_field(&self) -> &str {
        &self.time_field
    }

    pub fn min_seconds(&self) -> u64 {
        self.min_seconds
    }

    /// HTML to include in a form: the hidden honeypot field and the
    /// signed time field. CSS-hides the honeypot field (a `display: none`
    /// wrapper a human never sees).
    pub fn render(&self) -> String {
        let now = now_seconds();
        let token = self.time_token(now);
        format!(
            "<div style=\"display:none\" aria-hidden=\"true\">\
             <label for=\"{field}\">Leave this field empty</label>\
             <input type=\"text\" id=\"{field}\" name=\"{field}\" value=\"\" autocomplete=\"off\" tabindex=\"-1\">\
             </div>\
             <input type=\"hidden\" name=\"{time_field}\" value=\"{token}\">",
            field = self.field,
            time_field = self.time_field,
            token = token,
        )
    }

    /// Signed time token for a Unix timestamp: `{timestamp}.{hmac}`.
    pub fn time_token(&self, timestamp: u64) -> String {
        let mut mac = HmacSha256::new_from_slice(&self.secret).expect("HMAC key");
        mac.update(timestamp.to_string().as_bytes());
        format!("{timestamp}.{}", hex::encode(mac.finalize().into_bytes()))
    }

    fn verify_token(&self, token: &str) -> Option<u64> {
        let (timestamp, signature) = token.split_once('.')?;
        let timestamp: u64 = timestamp.parse().ok()?;
        let expected = {
            let mut mac = HmacSha256::new_from_slice(&self.secret).expect("HMAC key");
            mac.update(timestamp.to_string().as_bytes());
            mac.finalize().into_bytes()
        };
        let given = hex::decode(signature).ok()?;
        // `GenericArray::as_slice` is deprecated; slice via Deref.
        if constant_time_eq(&expected[..], given.as_slice()) {
            Some(timestamp)
        } else {
            None
        }
    }

    /// Validate submitted fields against the current time.
    pub fn validate(&self, fields: &HashMap<String, String>) -> Result<(), HoneypotError> {
        self.validate_at(fields, now_seconds())
    }

    /// Validate submitted fields against an explicit time (for tests).
    pub fn validate_at(
        &self,
        fields: &HashMap<String, String>,
        now: u64,
    ) -> Result<(), HoneypotError> {
        if !self.enabled {
            return Ok(());
        }
        if let Some(value) = fields.get(&self.field) {
            if !value.trim().is_empty() {
                return Err(HoneypotError::Filled);
            }
        }
        let Some(token) = fields.get(&self.time_field) else {
            return Err(HoneypotError::MissingToken);
        };
        let Some(rendered_at) = self.verify_token(token) else {
            return Err(HoneypotError::InvalidToken);
        };
        if rendered_at > now {
            return Err(HoneypotError::InvalidToken);
        }
        let age = now - rendered_at;
        if age < self.min_seconds {
            return Err(HoneypotError::TooFast {
                waited_seconds: age,
                min_seconds: self.min_seconds,
            });
        }
        if age > self.max_seconds {
            return Err(HoneypotError::Expired {
                age_seconds: age,
                max_seconds: self.max_seconds,
            });
        }
        Ok(())
    }
}

fn now_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Compare two byte strings without leaking, through timing, where they
/// first differ: every byte is always examined (XOR-accumulate), so a
/// wrong first byte takes as long as a wrong last byte. Length
/// mismatches reject immediately — lengths are not secret here (the
/// expected value is a fixed-length HMAC).
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn honeypot() -> Honeypot {
        let config = HoneypotConfig {
            enabled: true,
            field: "extra_email".to_string(),
            time_field: "honeypot_time".to_string(),
            min_seconds: 3,
            max_seconds: 7200,
            secret: "test-secret".to_string(),
        };
        Honeypot::new(&config)
    }

    fn fields(honeypot: &Honeypot, rendered_at: u64, filled: &str) -> HashMap<String, String> {
        HashMap::from([
            ("extra_email".to_string(), filled.to_string()),
            (
                "honeypot_time".to_string(),
                honeypot.time_token(rendered_at),
            ),
        ])
    }

    #[test]
    fn human_submission_passes() {
        let honeypot = honeypot();
        assert!(honeypot
            .validate_at(&fields(&honeypot, 1_000_000, ""), 1_000_010)
            .is_ok());
    }

    #[test]
    fn filled_honeypot_field_is_spam() {
        let honeypot = honeypot();
        assert_eq!(
            honeypot.validate_at(&fields(&honeypot, 1_000_000, "bot@example.com"), 1_000_010),
            Err(HoneypotError::Filled)
        );
    }

    #[test]
    fn too_fast_submission_is_spam() {
        let honeypot = honeypot();
        assert_eq!(
            honeypot.validate_at(&fields(&honeypot, 1_000_000, ""), 1_000_001),
            Err(HoneypotError::TooFast {
                waited_seconds: 1,
                min_seconds: 3
            })
        );
    }

    #[test]
    fn missing_or_tampered_token_is_spam() {
        let honeypot = honeypot();
        assert_eq!(
            honeypot.validate_at(&HashMap::new(), 1_000_010),
            Err(HoneypotError::MissingToken)
        );
        let mut bad = fields(&honeypot, 1_000_000, "");
        bad.insert("honeypot_time".to_string(), "1000000.deadbeef".to_string());
        assert_eq!(
            honeypot.validate_at(&bad, 1_000_010),
            Err(HoneypotError::InvalidToken)
        );
        let mut future = fields(&honeypot, 2_000_000, "");
        future.insert("honeypot_time".to_string(), honeypot.time_token(2_000_000));
        assert_eq!(
            honeypot.validate_at(&future, 1_000_010),
            Err(HoneypotError::InvalidToken)
        );
    }

    #[test]
    fn expired_form_is_spam() {
        let honeypot = honeypot();
        assert_eq!(
            honeypot.validate_at(&fields(&honeypot, 1_000_000, ""), 1_000_000 + 7201),
            Err(HoneypotError::Expired {
                age_seconds: 7201,
                max_seconds: 7200
            })
        );
    }

    #[test]
    fn disabled_honeypot_accepts_everything() {
        let mut config = HoneypotConfig {
            enabled: false,
            field: "extra_email".to_string(),
            time_field: "honeypot_time".to_string(),
            min_seconds: 3,
            max_seconds: 7200,
            secret: "test-secret".to_string(),
        };
        let honeypot = Honeypot::new(&config);
        assert!(honeypot
            .validate_at(
                &HashMap::from([("extra_email".to_string(), "bot".to_string())]),
                0
            )
            .is_ok());
        config.enabled = true;
        assert!(Honeypot::new(&config)
            .validate_at(&HashMap::new(), 0)
            .is_err());
    }

    #[test]
    fn render_contains_both_fields() {
        let html = honeypot().render();
        assert!(html.contains("name=\"extra_email\""));
        assert!(html.contains("name=\"honeypot_time\""));
    }

    #[test]
    fn token_comparison_is_constant_time_and_full_length() {
        // SECURITY (Phase 3): the HMAC comparison must not short-circuit
        // on the first differing byte (timing oracle), and must compare
        // the whole signature — a difference in the LAST byte, or a
        // length mismatch, must reject just like a first-byte difference.
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"xbc"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
        assert!(!constant_time_eq(b"", b"a"));
        assert!(constant_time_eq(b"", b""));
        // A token differing only in its final signature byte is rejected.
        let honeypot = honeypot();
        let good = honeypot.time_token(1_000_000);
        let mut tampered = good.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == '0' { '1' } else { '0' });
        assert_ne!(good, tampered);
        let mut bad = fields(&honeypot, 1_000_000, "");
        bad.insert("honeypot_time".to_string(), tampered);
        assert_eq!(
            honeypot.validate_at(&bad, 1_000_010),
            Err(HoneypotError::InvalidToken)
        );
    }
}
