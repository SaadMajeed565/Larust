use rupirate_lighthouse::{Lighthouse, LighthouseError, Report};

const SAMPLE: &str = r#"{
    "requestedUrl": "https://example.com/",
    "fetchTime": "2026-12-02T10:00:00.000Z",
    "categories": {
        "performance": {"score": 0.92},
        "accessibility": {"score": 1.0},
        "best-practices": {"score": 0.95},
        "seo": {"score": 0.88},
        "pwa": {"score": 0.5}
    }
}"#;

#[test]
fn parse_a_saved_report() {
    let report = Report::from_json(SAMPLE).unwrap();
    assert_eq!(report.performance, Some(0.92));
    assert!(!report.passes(0.9));
    assert!(report.passes(0.5));
}

#[test]
fn missing_lighthouse_binary_is_reported() {
    let err = Lighthouse::new()
        .url("https://example.com")
        .lighthouse_binary("no-such-lighthouse")
        .run()
        .unwrap_err();
    assert!(matches!(err, LighthouseError::BinaryNotFound(_)));
}
