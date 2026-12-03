//! Send debug output to the Ray desktop app over HTTP.
//!
//! The Ray app listens on `http://localhost:23517` by default. This crate
//! posts JSON payloads to it, mirroring the Spatie Ray client: if the app
//! is not running, sends are dropped (or reported, when using the
//! `Result`-returning methods) instead of crashing the program.
//!
//! # Async handlers
//!
//! The sync methods (`send`, `send_result`, …) are safe to call from an
//! async handler: the blocking HTTP send runs on a dedicated OS thread,
//! so no Tokio runtime is ever built or dropped on the async task.
//! Prefer the native async methods (`send_async`, `send_result_async`)
//! in async code — they use an async HTTP client and never block a
//! worker thread:
//!
//! ```rust,no_run
//! use rupirate_ray::Ray;
//!
//! # async fn example() {
//! let ray = Ray::new();
//! // Native async send — no blocking, no `spawn_blocking` needed.
//! ray.send_async("hello from an async handler").await;
//! # }
//! ```
//!
//! ```rust
//! use rupirate_ray::Ray;
//!
//! let ray = Ray::new();
//! // Sends "hello" to the Ray app if it is running; otherwise drops it.
//! ray.send("hello");
//! ray.label("user").send(42);
//! ```

use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;
use thiserror::Error;

/// Errors that can occur while talking to the Ray app.
#[derive(Debug, Error)]
pub enum RayError {
    /// The HTTP request to the Ray app failed (it is usually not running).
    #[error("could not reach the Ray app at {host}: {source}")]
    Unreachable {
        /// The host that was contacted.
        host: String,
        /// The underlying error.
        #[source]
        source: reqwest::Error,
    },
    /// Ray is disabled on this client.
    #[error("ray is disabled")]
    Disabled,
    /// The background thread running a sync send failed unexpectedly.
    #[error("ray send thread failed")]
    SendThreadFailed,
}

/// A client for the Ray desktop app.
#[derive(Debug, Clone)]
pub struct Ray {
    host: String,
    port: u16,
    enabled: bool,
    timeout: Duration,
}

impl Default for Ray {
    fn default() -> Self {
        Self::new()
    }
}

impl Ray {
    /// Create a client for the default Ray endpoint
    /// (`http://localhost:23517`).
    pub fn new() -> Self {
        Self {
            host: "localhost".to_string(),
            port: 23517,
            enabled: true,
            timeout: Duration::from_millis(250),
        }
    }

    /// Connect to a Ray app on a different host/port.
    pub fn endpoint(mut self, host: impl Into<String>, port: u16) -> Self {
        self.host = host.into();
        self.port = port;
        self
    }

    /// Enable or disable sending. A disabled client drops everything
    /// silently (useful behind a debug flag).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// How long to wait for the Ray app before giving up (default 250ms).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Send a value to Ray, ignoring any error (the Ray app may not be
    /// running). This is the usual call in application code.
    ///
    /// Safe to call from an async handler: the blocking HTTP send runs
    /// on a dedicated OS thread (see [`Ray::send_async`] for the native
    /// async variant).
    pub fn send(&self, value: impl Serialize) {
        let _ = self.send_result(value);
    }

    /// Send a value to Ray and report whether it arrived.
    ///
    /// Safe to call from an async handler: the blocking HTTP send runs
    /// on a dedicated OS thread.
    pub fn send_result(&self, value: impl Serialize) -> Result<(), RayError> {
        if !self.enabled {
            return Err(RayError::Disabled);
        }
        let payload = build_payload(&value);
        self.post(&payload)
    }

    /// Send a value to Ray from async code, ignoring any error. This is
    /// the preferred send in async handlers: it uses an async HTTP
    /// client and never blocks a worker thread.
    pub async fn send_async(&self, value: impl Serialize) {
        let _ = self.send_result_async(value).await;
    }

    /// Send a value to Ray from async code and report whether it
    /// arrived. Uses an async HTTP client; safe in any async context.
    pub async fn send_result_async(&self, value: impl Serialize) -> Result<(), RayError> {
        if !self.enabled {
            return Err(RayError::Disabled);
        }
        let payload = build_payload(&value);
        self.post_async(&payload).await
    }

    /// Send a value with a label shown next to it in Ray.
    pub fn label(&self, label: &str) -> LabeledRay<'_> {
        LabeledRay {
            ray: self,
            label: label.to_string(),
        }
    }

    /// Send a value in a colour in Ray.
    pub fn color(&self, color: &str) -> ColoredRay<'_> {
        ColoredRay {
            ray: self,
            color: color.to_string(),
        }
    }

    /// Tell Ray to clear its screen.
    pub fn clear_all(&self) {
        let _ = self.post(&json!({
            "type": "custom",
            "content": { "content": "", "label": "Clear all" },
            "meta": {},
        }));
    }

    /// Tell Ray to clear its screen, from async code.
    pub async fn clear_all_async(&self) {
        let _ = self
            .post_async(&json!({
                "type": "custom",
                "content": { "content": "", "label": "Clear all" },
                "meta": {},
            }))
            .await;
    }

    /// The JSON payload that [`Ray::send`] would post for `value`.
    /// Exposed so tests (and callers) can inspect the wire format.
    pub fn payload_for(&self, value: impl Serialize) -> Value {
        build_payload(&value)
    }

    /// The endpoint URL this client posts to.
    pub fn endpoint_url(&self) -> String {
        format!("http://{}:{}/", self.host, self.port)
    }

    /// Post `payload` to the Ray app with a blocking client.
    ///
    /// The blocking client builds (and drops) its own Tokio runtime,
    /// which panics if that happens on an async task ("Cannot drop a
    /// runtime in a context where blocking is not allowed"). The whole
    /// send therefore runs on a dedicated OS thread, so this method is
    /// safe to call from sync code *and* from async handlers.
    fn post(&self, payload: &Value) -> Result<(), RayError> {
        let payload = payload.clone();
        let endpoint = self.endpoint_url();
        let timeout = self.timeout;
        let handle = std::thread::spawn(move || post_blocking(&payload, &endpoint, timeout));
        handle.join().map_err(|_| RayError::SendThreadFailed)?
    }

    /// Post `payload` to the Ray app with an async client. Safe in any
    /// async context; never blocks a worker thread.
    async fn post_async(&self, payload: &Value) -> Result<(), RayError> {
        let client = reqwest::Client::builder()
            .timeout(self.timeout)
            .build()
            .map_err(|e| RayError::Unreachable {
                host: self.endpoint_url(),
                source: e,
            })?;
        client
            .post(self.endpoint_url())
            .json(payload)
            .send()
            .await
            .map_err(|e| RayError::Unreachable {
                host: self.endpoint_url(),
                source: e,
            })?;
        Ok(())
    }
}

/// The blocking HTTP send, run on a dedicated OS thread by
/// [`Ray::post`] — never on the caller's (possibly async) thread.
fn post_blocking(payload: &Value, endpoint: &str, timeout: Duration) -> Result<(), RayError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| RayError::Unreachable {
            host: endpoint.to_string(),
            source: e,
        })?;
    client
        .post(endpoint)
        .json(payload)
        .send()
        .map_err(|e| RayError::Unreachable {
            host: endpoint.to_string(),
            source: e,
        })?;
    Ok(())
}

/// Build the standard Ray payload for a value.
fn build_payload(value: &impl Serialize) -> Value {
    let content = serde_json::to_value(value).unwrap_or(Value::Null);
    json!({
        "type": "custom",
        "content": {
            "content": content,
            "label": "",
        },
        "meta": {},
    })
}

/// A Ray client with a label attached to the next send.
pub struct LabeledRay<'a> {
    ray: &'a Ray,
    label: String,
}

impl<'a> LabeledRay<'a> {
    /// Send a value with the label attached.
    pub fn send(&self, value: impl Serialize) {
        let _ = self.send_result(value);
    }

    /// Send a value with the label attached, reporting errors.
    pub fn send_result(&self, value: impl Serialize) -> Result<(), RayError> {
        if !self.ray.enabled {
            return Err(RayError::Disabled);
        }
        let mut payload = build_payload(&value);
        payload["content"]["label"] = Value::String(self.label.clone());
        self.ray.post(&payload)
    }

    /// Send a value with the label attached, from async code.
    pub async fn send_async(&self, value: impl Serialize) {
        let _ = self.send_result_async(value).await;
    }

    /// Send a value with the label attached, from async code,
    /// reporting errors.
    pub async fn send_result_async(&self, value: impl Serialize) -> Result<(), RayError> {
        if !self.ray.enabled {
            return Err(RayError::Disabled);
        }
        let mut payload = build_payload(&value);
        payload["content"]["label"] = Value::String(self.label.clone());
        self.ray.post_async(&payload).await
    }
}

/// A Ray client with a colour attached to the next send.
pub struct ColoredRay<'a> {
    ray: &'a Ray,
    color: String,
}

impl<'a> ColoredRay<'a> {
    /// Send a value with the colour attached.
    pub fn send(&self, value: impl Serialize) {
        let _ = self.send_result(value);
    }

    /// Send a value with the colour attached, reporting errors.
    pub fn send_result(&self, value: impl Serialize) -> Result<(), RayError> {
        if !self.ray.enabled {
            return Err(RayError::Disabled);
        }
        let mut payload = build_payload(&value);
        payload["content"]["color"] = Value::String(self.color.clone());
        self.ray.post(&payload)
    }

    /// Send a value with the colour attached, from async code.
    pub async fn send_async(&self, value: impl Serialize) {
        let _ = self.send_result_async(value).await;
    }

    /// Send a value with the colour attached, from async code,
    /// reporting errors.
    pub async fn send_result_async(&self, value: impl Serialize) -> Result<(), RayError> {
        if !self.ray.enabled {
            return Err(RayError::Disabled);
        }
        let mut payload = build_payload(&value);
        payload["content"]["color"] = Value::String(self.color.clone());
        self.ray.post_async(&payload).await
    }
}

/// Convenience constructor: a default [`Ray`] client.
pub fn ray() -> Ray {
    Ray::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    /// Spin up a tiny HTTP server that records one request body, then
    /// reply 200. Returns the port and the recorded body slot.
    fn mock_server() -> (u16, Arc<Mutex<Option<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let body_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let slot = body_slot.clone();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let body = request.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(body);
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            }
        });
        (port, body_slot)
    }

    #[test]
    fn payload_shape_matches_ray_format() {
        let ray = Ray::new();
        let payload = ray.payload_for("hello");
        assert_eq!(payload["type"], "custom");
        assert_eq!(payload["content"]["content"], "hello");
        assert_eq!(payload["content"]["label"], "");
    }

    #[test]
    fn payload_serializes_numbers_and_objects() {
        let ray = Ray::new();
        let payload = ray.payload_for(42);
        assert_eq!(payload["content"]["content"], 42);
        let payload = ray.payload_for(json!({"user": "ada"}));
        assert_eq!(payload["content"]["content"]["user"], "ada");
    }

    #[test]
    fn send_posts_json_to_the_endpoint() {
        let (port, slot) = mock_server();
        let ray = Ray::new().endpoint("127.0.0.1", port);
        ray.send_result("hello from test").unwrap();
        // Give the mock server a moment to record the request.
        for _ in 0..50 {
            if slot.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let body = slot.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap();
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["content"]["content"], "hello from test");
    }

    #[test]
    fn labeled_send_includes_the_label() {
        let (port, slot) = mock_server();
        let ray = Ray::new().endpoint("127.0.0.1", port);
        ray.label("user").send_result(7).unwrap();
        for _ in 0..50 {
            if slot.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let body = slot.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap();
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["content"]["label"], "user");
        assert_eq!(parsed["content"]["content"], 7);
    }

    #[test]
    fn disabled_client_returns_disabled_error() {
        let ray = Ray::new().enabled(false);
        assert!(matches!(
            ray.send_result("x").unwrap_err(),
            RayError::Disabled
        ));
    }

    #[test]
    fn unreachable_host_reports_unreachable() {
        // Port 1 is (practically) never listening.
        let ray = Ray::new()
            .endpoint("127.0.0.1", 1)
            .timeout(Duration::from_millis(200));
        assert!(matches!(
            ray.send_result("x").unwrap_err(),
            RayError::Unreachable { .. }
        ));
    }

    #[test]
    fn send_ignores_errors_when_ray_is_not_running() {
        let ray = Ray::new().endpoint("127.0.0.1", 1);
        // Must not panic.
        ray.send("dropped silently");
    }

    #[test]
    fn endpoint_url_is_correct() {
        assert_eq!(Ray::new().endpoint_url(), "http://localhost:23517/");
    }

    /// H7 (QA): calling the sync send path from inside an async handler
    /// must not panic. Pre-fix it panics with "Cannot drop a runtime
    /// in a context where blocking is not allowed" because `post()`
    /// builds/drops a `reqwest::blocking::Client` on the async task.
    #[tokio::test]
    async fn sync_send_from_async_context_does_not_panic() {
        let (port, slot) = mock_server();
        let ray = Ray::new().endpoint("127.0.0.1", port);
        // Must not panic, and the payload must still arrive.
        ray.send_result("hello from async").unwrap();
        for _ in 0..50 {
            if slot.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let body = slot.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap();
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["content"]["content"], "hello from async");
    }

    /// H7 (QA): the native async send path must work from an async
    /// context and deliver the payload.
    #[tokio::test]
    async fn async_send_from_async_context_delivers() {
        let (port, slot) = mock_server();
        let ray = Ray::new().endpoint("127.0.0.1", port);
        ray.send_result_async("hello async").await.unwrap();
        // Only one request is recorded by the single-accept mock server.
        for _ in 0..50 {
            if slot.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let body = slot.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap();
        let parsed: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(parsed["content"]["content"], "hello async");
    }

    /// H7 (QA): the async path reports unreachable hosts instead of
    /// panicking or hanging.
    #[tokio::test]
    async fn async_send_to_unreachable_host_reports_unreachable() {
        let ray = Ray::new()
            .endpoint("127.0.0.1", 1)
            .timeout(Duration::from_millis(200));
        assert!(matches!(
            ray.send_result_async("x").await.unwrap_err(),
            RayError::Unreachable { .. }
        ));
    }
}
