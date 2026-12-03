//! Fetch and validate SSL certificates for a host.
//!
//! [`SslCertificate::for_host`] opens a TLS connection to a host's port
//! 443, grabs the presented certificate chain, and parses the leaf
//! certificate with x509-parser. [`Certificate::from_der`] parses a
//! certificate from raw DER bytes without any network access, which is
//! how the tests exercise the parsing.
//!
//! ```rust
//! use rupirate_ssl_certificate::SslCertificate;
//!
//! // let cert = SslCertificate::for_host("example.com").unwrap();
//! // assert!(cert.is_valid());
//! // println!("expires in {} days", cert.days_until_expiry());
//! ```

use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use x509_parser::prelude::*;

/// Errors that can occur while fetching or parsing a certificate.
#[derive(Debug, Error)]
pub enum SslCertificateError {
    /// The host name is not a valid DNS name for TLS (SNI).
    #[error("invalid host name {0:?}: {1}")]
    InvalidHost(String, String),
    /// The TCP connection could not be established.
    #[error("could not connect to {host}:{port}: {source}")]
    ConnectionFailed {
        /// The host.
        host: String,
        /// The port.
        port: u16,
        /// The underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The TLS handshake failed.
    #[error("TLS handshake with {0} failed: {1}")]
    HandshakeFailed(String, String),
    /// The server presented no certificates.
    #[error("server presented no certificates")]
    NoCertificates,
    /// A certificate's DER could not be parsed.
    #[error("could not parse certificate: {0}")]
    InvalidCertificate(String),
    /// A plain I/O error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// A parsed X.509 certificate (the leaf of a TLS handshake, or any DER
/// certificate via [`Certificate::from_der`]).
#[derive(Debug, Clone)]
pub struct Certificate {
    /// DER-encoded certificate bytes.
    der: Vec<u8>,
    /// Subject distinguished name, e.g. `CN=example.com`.
    pub subject: String,
    /// Issuer distinguished name.
    pub issuer: String,
    /// Not-before time (Unix timestamp).
    pub not_before: i64,
    /// Not-after time (Unix timestamp).
    pub not_after: i64,
    /// DNS names from the Subject Alternative Name extension.
    pub dns_names: Vec<String>,
    /// Common name, if present.
    pub common_name: Option<String>,
}

impl Certificate {
    /// Parse a certificate from DER bytes.
    pub fn from_der(der: &[u8]) -> Result<Self, SslCertificateError> {
        let (_, cert) = X509Certificate::from_der(der)
            .map_err(|e| SslCertificateError::InvalidCertificate(e.to_string()))?;
        let validity = cert.validity();
        let mut dns_names = Vec::new();
        if let Ok(Some(san)) = cert.subject_alternative_name() {
            for name in san.value.general_names.iter() {
                if let GeneralName::DNSName(dns) = name {
                    dns_names.push(dns.to_string());
                }
            }
        }
        let common_name = cert
            .subject()
            .iter_common_name()
            .next()
            .map(|cn| cn.as_slice())
            .and_then(|bytes| String::from_utf8(bytes.to_vec()).ok());
        Ok(Self {
            der: der.to_vec(),
            subject: cert.subject().to_string(),
            issuer: cert.issuer().to_string(),
            not_before: validity.not_before.timestamp(),
            not_after: validity.not_after.timestamp(),
            dns_names,
            common_name,
        })
    }

    /// The raw DER bytes of the certificate.
    pub fn der(&self) -> &[u8] {
        &self.der
    }

    /// Current Unix timestamp.
    fn now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    /// `true` when the current time is inside the validity window.
    pub fn is_valid(&self) -> bool {
        let now = Self::now();
        now >= self.not_before && now <= self.not_after
    }

    /// `true` when the certificate has expired.
    pub fn is_expired(&self) -> bool {
        Self::now() > self.not_after
    }

    /// Whole days until expiry (negative when expired).
    pub fn days_until_expiry(&self) -> i64 {
        (self.not_after - Self::now()) / 86_400
    }

    /// Does the certificate cover `domain`? Checks the SAN DNS names
    /// (with `*.example.com` wildcard support) and falls back to the
    /// common name.
    pub fn matches_domain(&self, domain: &str) -> bool {
        let domain = domain.to_ascii_lowercase();
        for name in &self.dns_names {
            if dns_matches(&name.to_ascii_lowercase(), &domain) {
                return true;
            }
        }
        if let Some(cn) = &self.common_name {
            return dns_matches(&cn.to_ascii_lowercase(), &domain);
        }
        false
    }
}

fn dns_matches(pattern: &str, domain: &str) -> bool {
    if pattern == domain {
        return true;
    }
    if let Some(suffix) = pattern.strip_prefix("*.") {
        if let Some((_, rest)) = domain.split_once('.') {
            return rest == suffix;
        }
    }
    false
}

/// Fetch the leaf certificate presented by `host` on port 443.
pub struct SslCertificate;

impl SslCertificate {
    /// Fetch and parse the certificate for `host` (port 443).
    pub fn for_host(host: &str) -> Result<Certificate, SslCertificateError> {
        Self::for_host_port(host, 443)
    }

    /// Fetch and parse the certificate for `host` on `port`.
    pub fn for_host_port(host: &str, port: u16) -> Result<Certificate, SslCertificateError> {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(
            webpki_roots::TLS_SERVER_ROOTS
                .iter()
                .cloned(),
        );
        // Pin the crypto provider explicitly: the workspace may compile
        // rustls with both aws-lc-rs and ring (feature unification across
        // crates), in which case CryptoProvider::get_default() panics
        // because it cannot pick one. Using builder_with_provider avoids
        // the process-global default entirely.
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .expect("TLS 1.2/1.3 are always available")
            .with_root_certificates(roots)
            .with_no_client_auth();
        let server_name = rustls::pki_types::ServerName::try_from(host.to_string())
            .map_err(|e| SslCertificateError::InvalidHost(host.to_string(), e.to_string()))?;
        let mut conn = rustls::ClientConnection::new(Arc::new(config), server_name)
            .map_err(|e| SslCertificateError::HandshakeFailed(host.to_string(), e.to_string()))?;
        let mut sock = TcpStream::connect((host, port)).map_err(|e| {
            SslCertificateError::ConnectionFailed {
                host: host.to_string(),
                port,
                source: e,
            }
        })?;
        sock.set_read_timeout(Some(Duration::from_secs(10))).ok();
        sock.set_write_timeout(Some(Duration::from_secs(10))).ok();
        // Complete the handshake; the TLS alert on failure is surfaced
        // as an I/O error, which we translate.
        conn.complete_io(&mut sock).map_err(|e| {
            SslCertificateError::HandshakeFailed(host.to_string(), e.to_string())
        })?;
        let certs = conn
            .peer_certificates()
            .ok_or(SslCertificateError::NoCertificates)?;
        let leaf = certs
            .first()
            .ok_or(SslCertificateError::NoCertificates)?;
        let cert = Certificate::from_der(leaf.as_ref())?;
        // Best-effort clean shutdown; ignore errors.
        let _ = conn.send_close_notify();
        Ok(cert)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// Generate a self-signed cert with the openssl CLI and return its
    /// DER bytes. Skipped (test passes vacuously) if openssl is missing.
    fn self_signed_der() -> Option<Vec<u8>> {
        let dir = std::env::temp_dir().join(format!(
            "rupirate-ssl-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok()?;
        let key = dir.join("key.pem");
        let cert = dir.join("cert.pem");
        let status = Command::new("openssl")
            .args([
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-keyout",
                key.to_str()?,
                "-out",
                cert.to_str()?,
                "-days",
                "365",
                "-nodes",
                "-subj",
                "/CN=example.com/O=Rupirate Test",
                "-addext",
                "subjectAltName=DNS:example.com,DNS:www.example.com,DNS:*.wild.example.com",
            ])
            .output()
            .ok()?;
        if !status.status.success() {
            return None;
        }
        let der = Command::new("openssl")
            .args(["x509", "-in", cert.to_str()?, "-outform", "DER"])
            .output()
            .ok()?;
        let _ = std::fs::remove_dir_all(&dir);
        if der.status.success() {
            Some(der.stdout)
        } else {
            None
        }
    }

    #[test]
    fn parses_a_self_signed_certificate() {
        let Some(der) = self_signed_der() else {
            return; // openssl not available here; nothing to test
        };
        let cert = Certificate::from_der(&der).unwrap();
        assert!(cert.subject.contains("example.com"));
        assert!(cert.is_valid());
        assert!(!cert.is_expired());
        assert!(cert.days_until_expiry() > 300);
        assert_eq!(cert.dns_names.len(), 3);
        assert!(cert.dns_names.contains(&"example.com".to_string()));
        assert!(cert.dns_names.contains(&"www.example.com".to_string()));
        assert_eq!(cert.common_name.as_deref(), Some("example.com"));
        assert!(!cert.der().is_empty());
    }

    #[test]
    fn domain_matching_with_wildcards() {
        let Some(der) = self_signed_der() else {
            return;
        };
        let cert = Certificate::from_der(&der).unwrap();
        assert!(cert.matches_domain("example.com"));
        assert!(cert.matches_domain("www.example.com"));
        assert!(cert.matches_domain("api.wild.example.com"));
        assert!(!cert.matches_domain("other.com"));
        assert!(!cert.matches_domain("deep.api.wild.example.com"));
    }

    #[test]
    fn invalid_der_is_an_error() {
        assert!(matches!(
            Certificate::from_der(b"not a certificate").unwrap_err(),
            SslCertificateError::InvalidCertificate(_)
        ));
    }

    #[test]
    fn expired_certificate_reports_expired() {
        // A certificate whose validity window ended in 2020.
        let Some(der) = self_signed_der() else {
            return;
        };
        let mut cert = Certificate::from_der(&der).unwrap();
        cert.not_after = 1_577_836_800; // 2020-01-01
        cert.not_before = 1_546_300_800; // 2019-01-01
        assert!(cert.is_expired());
        assert!(!cert.is_valid());
        assert!(cert.days_until_expiry() < 0);
    }

    #[test]
    fn invalid_host_is_an_error() {
        // An empty host cannot be a TLS server name.
        assert!(matches!(
            SslCertificate::for_host("").unwrap_err(),
            SslCertificateError::InvalidHost(..)
        ));
    }

    #[test]
    fn unreachable_host_reports_connection_failed() {
        // 127.0.0.1:1 refuses connections.
        let err = SslCertificate::for_host_port("127.0.0.1", 1).unwrap_err();
        assert!(matches!(
            err,
            SslCertificateError::ConnectionFailed { .. }
        ));
    }

    /// Live network test: fetch a real certificate. Ignored by default
    /// because it needs internet access; run with
    /// `cargo test -p rupirate-ssl-certificate -- --ignored`.
    #[test]
    #[ignore]
    fn live_fetch_of_example_com() {
        let cert = SslCertificate::for_host("example.com").unwrap();
        assert!(cert.is_valid());
        assert!(cert.matches_domain("example.com"));
    }
}
