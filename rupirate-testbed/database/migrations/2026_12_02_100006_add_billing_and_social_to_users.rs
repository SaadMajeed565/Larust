use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("stripe_id").nullable();
            table.string("provider").nullable();
            table.string("provider_id").nullable();
        })
        .await
}
