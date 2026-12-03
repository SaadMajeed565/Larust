use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("invoices", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("number").unique();
            table.big_integer("amount_cents");
            table.string("currency");
            table.string("status");
            table.string("stripe_invoice_id").nullable();
            table.timestamps();
        })
        .await
}
