use laravel::console::Console;
use laravel::container::Inject;

use crate::permissions::Permissions;

/// Create a role.
#[laravel::console::command("permission:create-role")]
pub async fn create_role(
    console: &mut Console,
    permissions: Inject<Permissions>,
    name: String,
) -> laravel::Result<()> {
    let role = permissions.create_role(&name, None).await?;
    console.line(&format!("Created role '{}' (id {}).", role.name, role.id));
    Ok(())
}

/// Create a permission.
#[laravel::console::command("permission:create-permission")]
pub async fn create_permission(
    console: &mut Console,
    permissions: Inject<Permissions>,
    name: String,
) -> laravel::Result<()> {
    let permission = permissions.create_permission(&name, None).await?;
    console.line(&format!(
        "Created permission '{}' (id {}).",
        permission.name, permission.id
    ));
    Ok(())
}

/// Clear the cached permissions.
#[laravel::console::command("permission:cache-reset")]
pub async fn cache_reset(
    console: &mut Console,
    permissions: Inject<Permissions>,
) -> laravel::Result<()> {
    permissions.forget_cached_permissions();
    console.line("Permission cache cleared.");
    Ok(())
}
