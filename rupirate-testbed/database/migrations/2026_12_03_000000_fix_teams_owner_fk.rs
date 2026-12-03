use laravel::db::AnyTransaction;

/// Fix the teams.owner_id foreign key created by
/// 2026_12_02_100000_create_teams_table: `foreign_id("owner_id").constrained()`
/// derives the referenced table by pluralizing the column name, so it created
/// `REFERENCES owners (id)` — a table that does not exist. SQLite accepts the
/// broken FK at migration time and only fails on INSERT, so the seed died with
/// "no such table: main.owners" at the first teams insert. The correct form is
/// `.references("users")` (see the blueprint docs example for author_id).
/// Migrations are forward-only, so drop and recreate both tables here.
/// (No rows exist yet: the seed failed before inserting any team.)
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema().drop_if_exists("team_user").await?;
    tx.schema().drop_if_exists("teams").await?;

    tx.schema()
        .create("teams", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table
                .foreign_id("owner_id")
                .references("users")
                .cascade_on_delete();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("team_user", |table| {
            table.id();
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("role");
            table.timestamps();
            table.unique(["team_id", "user_id"]);
        })
        .await
}
