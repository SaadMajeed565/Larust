use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::User;

#[model]
pub struct Invoice {
    pub id: i64,
    pub user_id: i64,
    pub number: String,
    pub amount_cents: i64,
    pub currency: String,
    pub status: String,
    pub stripe_invoice_id: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

impl Invoice {
    /// Amount in major currency units (dollars for USD), display only.
    pub fn amount_major(&self) -> f64 {
        self.amount_cents as f64 / 100.0
    }
}

#[factory(Invoice)]
pub struct InvoiceFactory;

impl InvoiceFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Invoice> {
        create!(Invoice {
            user: User::factory(),
            number: format!("INV-{}", fake.unique().alphanumeric(8)),
            amount_cents: fake.number(500..=99900),
            currency: "usd",
            status: "paid",
            stripe_invoice_id: None,
        })
    }
}
