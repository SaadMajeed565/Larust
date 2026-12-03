use laravel::console::Console;
use laravel::mail::{self, Mailable, Message};

/// A tiny test mailable for `mailcoach-mailer:send-test`.
pub struct TestMail;

impl Mailable for TestMail {
    fn build(&self) -> laravel::Result<Message> {
        Ok(Message::new()
            .subject("Mailcoach test mail")
            .text("This is a test mail sent through Mailcoach."))
    }
}

/// Send a test mail through Mailcoach to the given address.
#[laravel::console::command("mailcoach-mailer:send-test")]
pub async fn send_test(console: &mut Console, to: String) -> laravel::Result<()> {
    mail::mailer("mailcoach")
        .to(to.as_str())
        .send(TestMail)
        .await?;
    console.line(&format!("Test mail sent to {to} through Mailcoach."));
    Ok(())
}
