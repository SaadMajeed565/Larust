use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use laravel::time::{Dates, ToSpan};

use crate::models::User;

#[model]
pub struct Subscription {
    pub id: i64,
    pub user_id: i64,
    pub stripe_subscription_id: Option<String>,
    pub price_id: String,
    pub status: String,
    pub current_period_start: Timestamp,
    pub current_period_end: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[factory(Subscription)]
pub struct SubscriptionFactory;

impl SubscriptionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Subscription> {
        let start = laravel::now();
        let end = start.plus(30.days());
        create!(Subscription {
            user: User::factory(),
            stripe_subscription_id: None,
            price_id: fake.pick(&["price_monthly", "price_yearly"]).to_string(),
            status: "active",
            current_period_start: start,
            current_period_end: end,
        })
    }
}
