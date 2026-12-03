use laravel::db::AnyTransaction;

/// Roles, permissions, and their links to models and each other,
/// following Spatie Permission's table layout.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("roles", |table| {
            table.id();
            table.string("name");
            table.string("guard_name");
            table.timestamps();
            table.unique(["name", "guard_name"]);
        })
        .await?;
    tx.schema()
        .create("permissions", |table| {
            table.id();
            table.string("name");
            table.string("guard_name");
            table.timestamps();
            table.unique(["name", "guard_name"]);
        })
        .await?;
    tx.schema()
        .create("model_has_roles", |table| {
            table.big_integer("role_id");
            table.string("model_type");
            table.big_integer("model_id");
            table.index(["model_type", "model_id"]);
            table.index(["role_id"]);
        })
        .await?;
    tx.schema()
        .create("model_has_permissions", |table| {
            table.big_integer("permission_id");
            table.string("model_type");
            table.big_integer("model_id");
            table.index(["model_type", "model_id"]);
            table.index(["permission_id"]);
        })
        .await?;
    tx.schema()
        .create("role_has_permissions", |table| {
            table.big_integer("role_id");
            table.big_integer("permission_id");
            table.index(["role_id"]);
            table.index(["permission_id"]);
        })
        .await
}
