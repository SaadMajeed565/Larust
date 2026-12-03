use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("subscriptions", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("stripe_subscription_id").nullable();
            table.string("price_id");
            table.string("status");
            table.timestamp("current_period_start");
            table.timestamp("current_period_end");
            table.timestamps();
        })
        .await
}
