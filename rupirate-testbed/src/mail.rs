use laravel::mail::Mailable;

/// Welcome email for new users (renders resources/views/mail/welcome-mail.html).
#[derive(Mailable)]
#[mail(subject = "Welcome to the Rupirate Testbed")]
pub struct WelcomeMail {
    pub name: String,
}

/// Weekly digest: pre-rendered markdown HTML.
#[derive(Mailable)]
#[mail(subject = "Your weekly digest")]
pub struct DigestMail {
    pub html: String,
}

/// Invoice paid receipt.
#[derive(Mailable)]
#[mail(subject = "Invoice #{invoice_id} is paid")]
pub struct InvoicePaidEmail {
    pub name: String,
    pub invoice_id: i64,
}
