use rupirate_ssl_certificate::{Certificate, SslCertificate, SslCertificateError};

#[test]
fn invalid_der_is_rejected() {
    assert!(matches!(
        Certificate::from_der(b"garbage").unwrap_err(),
        SslCertificateError::InvalidCertificate(_)
    ));
}

#[test]
fn unreachable_host_is_reported() {
    let err = SslCertificate::for_host_port("127.0.0.1", 1).unwrap_err();
    assert!(matches!(
        err,
        SslCertificateError::ConnectionFailed { .. }
    ));
}
