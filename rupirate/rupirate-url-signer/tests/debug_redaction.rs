use rupirate_url_signer::UrlSigner;

#[test]
fn debug_output_redacts_signing_secret() {
    // QA Phase 4: Debug must never print the HMAC signing key.
    let signer = UrlSigner::with_str_secret("CANARY_SIGNING_SECRET_12345");
    let debug = format!("{signer:?}");
    assert!(
        !debug.contains("CANARY_SIGNING_SECRET_12345"),
        "UrlSigner Debug leaked the signing secret: {debug}"
    );
    // The raw key bytes must not appear either (Debug of Vec<u8> prints numbers).
    assert!(
        !debug.contains("67, 65, 78"),
        "UrlSigner Debug leaked signing-key bytes: {debug}"
    );
}
