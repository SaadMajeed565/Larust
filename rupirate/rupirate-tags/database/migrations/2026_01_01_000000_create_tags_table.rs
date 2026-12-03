use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tags", |table| {
            table.id();
            table.string("name");
            table.string("slug");
            table.string("type").nullable();
            table.timestamps();
            table.unique(["slug", "type"]);
        })
        .await
}
