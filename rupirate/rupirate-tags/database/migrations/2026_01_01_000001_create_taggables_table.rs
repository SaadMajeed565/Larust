use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("taggables", |table| {
            table.id();
            table.integer("tag_id");
            table.string("taggable_type");
            table.integer("taggable_id");
            table.timestamps();
            table.unique(["tag_id", "taggable_type", "taggable_id"]);
            table.index(["taggable_type", "taggable_id"]);
        })
        .await
}
