use laravel::notification;

use crate::mail::InvoicePaidEmail;
use crate::models::{Invoice, User};

/// Notify a user that their invoice was paid (mail + SMS channels).
pub struct InvoicePaid {
    pub invoice: Invoice,
}

#[notification]
impl InvoicePaid {
    fn mail(&self, user: &User) -> impl laravel::mail::Mailable {
        InvoicePaidEmail {
            name: user.name.clone(),
            invoice_id: self.invoice.id,
        }
    }

    fn sms(&self, _user: &User) -> String {
        format!("Invoice #{} is paid. Thanks!", self.invoice.id)
    }
}
