use laravel::db::AnyTransaction;

/// The `redirects` table: database-backed redirect rules, used when an
/// application wants rules in the database instead of (or as well as)
/// the `MISSING_PAGE_REDIRECTOR_RULES` config.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("redirects", |table| {
            table.id();
            table.string("old_url");
            table.string("new_url");
            table.integer("status_code").default(301);
            table.timestamps();
            table.unique(["old_url"]);
        })
        .await
}
