use rupirate_browsershot::{Browsershot, BrowsershotError, OutputKind};
use std::path::Path;

#[test]
fn public_api_builds_expected_chrome_args() {
    let args = Browsershot::url("https://example.com")
        .window_size(1024, 768)
        .hide_scrollbars()
        .command_args(OutputKind::Screenshot, Path::new("/tmp/shot.png"));
    assert!(args.contains(&"--screenshot=/tmp/shot.png".to_string()));
    assert!(args.contains(&"--window-size=1024,768".to_string()));
}

#[test]
fn missing_chrome_binary_is_reported() {
    let err = Browsershot::url("https://example.com")
        .chrome_binary("no-such-chrome-here")
        .pdf("/tmp/out.pdf")
        .unwrap_err();
    assert!(matches!(err, BrowsershotError::BinaryNotFound(_)));
}
