use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tenants", |table| {
            table.string("id").primary();
            table.string("domain").unique();
            table.string("database");
            table.timestamps();
        })
        .await
}
