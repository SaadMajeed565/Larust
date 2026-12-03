use laravel::http::client;
use laravel::mail::{self, Mailable, Message};
use laravel::Application;
use rupirate_mailcoach_mailer::{MailcoachMailerServiceProvider, MailcoachOptions};

/// Minimal test application: testing env, Mailcoach credentials, and
/// the mailer provider.
fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("MAILCOACH_DOMAIN", "my-app.mailcoach.app")
        .with_env("MAILCOACH_API_TOKEN", "test-token")
        .with_providers(|providers| {
            providers.add(MailcoachMailerServiceProvider);
        })
        .create()
}

pub struct OrderMail {
    pub name: String,
}

impl Mailable for OrderMail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new()
            .subject("Your order shipped")
            .text(format!("Hi {}, your order shipped!", self.name))
            .with(MailcoachOptions {
                mail_name: Some("order-shipped".into()),
                ..Default::default()
            }))
    }
}

#[laravel::test(app = create)]
async fn send_goes_to_mailcoach_api(_app: Application) {
    let http = client::fake().with(
        "my-app.mailcoach.app/*",
        client::response().json(serde_json::json!({ "uuid": "send-uuid-123" })),
    );

    mail::mailer("mailcoach")
        .to("john@example.com")
        .send(OrderMail {
            name: "John".into(),
        })
        .await
        .unwrap();

    http.assert_sent(|request| {
        request.url().contains("/api/transactional-mails/send")
            && request.header("authorization") == Some("Bearer test-token")
    });
    let sent = http.sent();
    assert_eq!(sent.len(), 1);
    let body: serde_json::Value = sent[0].json().unwrap();
    assert_eq!(body["to"], "john@example.com");
    assert_eq!(body["subject"], "Your order shipped");
    assert_eq!(body["mail_name"], "order-shipped");
    assert_eq!(body["text"], "Hi John, your order shipped!");
}

#[laravel::test(app = create)]
async fn failed_connection_surfaces_as_error(_app: Application) {
    let _http = client::fake().with("my-app.mailcoach.app/*", client::failed_connection());

    let err = mail::mailer("mailcoach")
        .to("john@example.com")
        .send(OrderMail {
            name: "John".into(),
        })
        .await
        .unwrap_err();
    assert!(!err.to_string().is_empty());
}
