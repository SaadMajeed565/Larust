use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("posts", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.foreign_id("team_id").nullable().constrained().null_on_delete();
            table.string("title");
            table.string("slug").unique();
            table.long_text("body");
            table.text("excerpt").nullable();
            table.string("status");
            table.timestamp("published_at").nullable();
            table.json("translations");
            table.timestamps();
            table.index(["user_id", "published_at"]);
        })
        .await
}
