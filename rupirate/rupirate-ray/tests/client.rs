use rupirate_ray::{Ray, RayError};
use serde_json::json;

#[test]
fn payload_shape() {
    let payload = Ray::new().payload_for(json!({"k": "v"}));
    assert_eq!(payload["type"], "custom");
    assert_eq!(payload["content"]["content"]["k"], "v");
}

#[test]
fn disabled_client_does_not_send() {
    let ray = Ray::new().enabled(false);
    assert!(matches!(
        ray.send_result("x").unwrap_err(),
        RayError::Disabled
    ));
    // The fire-and-forget path must not panic either.
    ray.send("x");
}

#[test]
fn unreachable_host_is_reported() {
    let ray = Ray::new()
        .endpoint("127.0.0.1", 1)
        .timeout(std::time::Duration::from_millis(200));
    assert!(matches!(
        ray.send_result("x").unwrap_err(),
        RayError::Unreachable { .. }
    ));
}
