//! The Mailcoach transport: send a rendered email through Mailcoach's
//! transactional mail API.

use laravel::http::client;
use laravel::mail::{Address, Email, SentMessage, Transport, TransportOption};
use serde_json::{json, Value};

/// Per-email options for the Mailcoach transport, attached to a mailable
/// with `MailMessage::with(MailcoachOptions { .. })`:
///
/// ```ignore
/// MailMessage::new()
///     .subject("Welcome!")
///     .with(MailcoachOptions { mail_name: Some("welcome".into()), ..Default::default() })
/// ```
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct MailcoachOptions {
    /// Name (or UUID) of a saved transactional mail template in Mailcoach.
    /// When set, Mailcoach renders that template instead of `html`/`text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_name: Option<String>,
    /// Log the email in Mailcoach without sending it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fake: Option<bool>,
    /// Store the email in Mailcoach's transactional log (default `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<bool>,
    /// The Mailcoach mailer to send with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailer: Option<String>,
}

impl TransportOption for MailcoachOptions {
    const NAME: &'static str = "mailcoach.options";
}

/// Sends rendered email through Mailcoach Cloud or a self-hosted
/// Mailcoach, via `POST /api/transactional-mails/send`.
pub struct MailcoachTransport {
    domain: String,
    token: String,
    api_base_url: String,
}

impl MailcoachTransport {
    pub fn new(
        domain: impl Into<String>,
        token: impl Into<String>,
        api_base_url: impl Into<String>,
    ) -> Self {
        Self {
            domain: domain.into(),
            token: token.into(),
            api_base_url: api_base_url.into(),
        }
    }

    /// The API endpoint emails are posted to.
    pub fn endpoint(&self) -> Result<String, laravel::Error> {
        if !self.api_base_url.is_empty() {
            Ok(format!(
                "{}/api/transactional-mails/send",
                self.api_base_url.trim_end_matches('/')
            ))
        } else if !self.domain.is_empty() {
            Ok(format!(
                "https://{}/api/transactional-mails/send",
                self.domain.trim_end_matches('/')
            ))
        } else {
            Err(laravel::Error::msg(
                "Mailcoach domain is not configured (MAILCOACH_DOMAIN or MAILCOACH_API_BASE_URL)",
            ))
        }
    }
}

/// Format one address as Mailcoach expects: `Name <email@example.com>`
/// or just the email when there is no name.
pub fn format_address(address: &Address) -> String {
    match address.name() {
        Some(name) if !name.is_empty() => format!("{name} <{}>", address.email()),
        _ => address.email().to_string(),
    }
}

fn format_addresses(addresses: &[Address]) -> Vec<String> {
    addresses.iter().map(format_address).collect()
}

/// Build the Mailcoach `transactional-mails/send` payload from an email's
/// parts. Pure, so it is unit-testable without a rendered `Email`.
/// The nine arguments are the email's parts; grouping them into a
/// struct would break this public helper's callers, so the
/// too-many-arguments lint is allowed here by design.
#[allow(clippy::too_many_arguments)]
pub fn build_payload(
    from: &str,
    to: &[String],
    cc: &[String],
    bcc: &[String],
    reply_to: &[String],
    subject: &str,
    html: Option<&str>,
    text: Option<&str>,
    options: &MailcoachOptions,
) -> Value {
    let mut payload = json!({
        "from": from,
        "to": to.join(", "),
        "subject": subject,
    });
    if !cc.is_empty() {
        payload["cc"] = json!(cc.join(", "));
    }
    if !bcc.is_empty() {
        payload["bcc"] = json!(bcc.join(", "));
    }
    if !reply_to.is_empty() {
        payload["reply_to"] = json!(reply_to.join(", "));
    }
    if let Some(html) = html {
        payload["html"] = json!(html);
    }
    if let Some(text) = text {
        payload["text"] = json!(text);
    }
    if let Some(mail_name) = &options.mail_name {
        payload["mail_name"] = json!(mail_name);
    }
    if let Some(fake) = options.fake {
        payload["fake"] = json!(fake);
    }
    if let Some(store) = options.store {
        payload["store"] = json!(store);
    }
    if let Some(mailer) = &options.mailer {
        payload["mailer"] = json!(mailer);
    }
    payload
}

impl Transport for MailcoachTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        if self.token.is_empty() {
            return Err(laravel::Error::msg(
                "Mailcoach API token is not configured (MAILCOACH_API_TOKEN)",
            ));
        }
        let url = self.endpoint()?;
        let options = email.option::<MailcoachOptions>()?.unwrap_or_default();
        // Mailcoach wants display names, so format each address list
        // with names for `from`/`to`/`cc`/`bcc`/`reply_to`.
        let payload = build_payload(
            &format_address(email.from()),
            &format_addresses(email.to()),
            &format_addresses(email.cc()),
            &format_addresses(email.bcc()),
            &format_addresses(email.reply_to()),
            email.subject(),
            email.html(),
            email.text(),
            &options,
        );
        let response = client::post(url)
            .token(&self.token)
            .json(payload)
            .send()
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        let response = response
            .ensure_successful()
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        let body = response
            .json::<Value>()
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        match body.get("uuid").and_then(|u| u.as_str()) {
            Some(uuid) => Ok(SentMessage::new(uuid)),
            None => Ok(SentMessage::default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_includes_addresses_and_bodies() {
        let payload = build_payload(
            "Taylor <taylor@example.com>",
            &["John <john@example.com>".to_string()],
            &[],
            &["boss@example.com".to_string()],
            &["reply@example.com".to_string()],
            "Hello",
            Some("<p>Hi</p>"),
            Some("Hi"),
            &MailcoachOptions::default(),
        );
        assert_eq!(payload["from"], "Taylor <taylor@example.com>");
        assert_eq!(payload["to"], "John <john@example.com>");
        assert_eq!(payload["bcc"], "boss@example.com");
        assert_eq!(payload["reply_to"], "reply@example.com");
        assert_eq!(payload["subject"], "Hello");
        assert_eq!(payload["html"], "<p>Hi</p>");
        assert_eq!(payload["text"], "Hi");
        assert!(payload.get("cc").is_none());
        assert!(payload.get("mail_name").is_none());
    }

    #[test]
    fn payload_with_template_options() {
        let options = MailcoachOptions {
            mail_name: Some("welcome".into()),
            fake: Some(true),
            store: Some(false),
            mailer: Some("transactional".into()),
        };
        let payload = build_payload(
            "a@example.com",
            &["b@example.com".to_string()],
            &[],
            &[],
            &[],
            "Hi",
            None,
            None,
            &options,
        );
        assert_eq!(payload["mail_name"], "welcome");
        assert_eq!(payload["fake"], true);
        assert_eq!(payload["store"], false);
        assert_eq!(payload["mailer"], "transactional");
    }

    #[test]
    fn endpoint_prefers_base_url() {
        let t = MailcoachTransport::new("app.mailcoach.app", "token", "http://internal:8080/");
        assert_eq!(
            t.endpoint().unwrap(),
            "http://internal:8080/api/transactional-mails/send"
        );
        let t = MailcoachTransport::new("app.mailcoach.app", "token", "");
        assert_eq!(
            t.endpoint().unwrap(),
            "https://app.mailcoach.app/api/transactional-mails/send"
        );
        let t = MailcoachTransport::new("", "token", "");
        assert!(t.endpoint().is_err());
    }

    #[test]
    fn format_address_with_and_without_name() {
        assert_eq!(
            format_address(&Address::new("a@example.com").with_name("Ann")),
            "Ann <a@example.com>"
        );
        assert_eq!(
            format_address(&Address::new("a@example.com")),
            "a@example.com"
        );
    }
}
