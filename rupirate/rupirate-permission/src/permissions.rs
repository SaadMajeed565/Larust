//! The permissions service: roles, permissions, and checks.
//!
//! Models are identified by (`model_type`, `model_id`) — e.g. `("user", 42)` —
//! so any model can hold roles and permissions without the package
//! knowing about the app's model types.

use std::collections::HashMap;
use std::sync::RwLock;

use laravel::db;

use crate::roles::{Permission, Role};

/// Database-backed roles and permissions, in the shape of Spatie
/// Permission: `give_role`, `has_role`, `has_permission` (`can`), direct
/// permissions, and permissions inherited through roles.
pub struct Permissions {
    default_guard: String,
    /// Cached permission names per model, cleared on any write.
    cache: RwLock<HashMap<(String, i64), Vec<Permission>>>,
}

impl Permissions {
    pub fn new(default_guard: impl Into<String>) -> Self {
        Self {
            default_guard: default_guard.into(),
            cache: RwLock::new(HashMap::new()),
        }
    }

    fn now() -> laravel::time::Timestamp {
        laravel::now().timestamp()
    }

    // -- roles & permissions ------------------------------------------------

    /// Create a role, or return the existing one with the same name/guard.
    pub async fn create_role(&self, name: &str, guard: Option<&str>) -> laravel::Result<Role> {
        validate_name(name, "role")?;
        let guard = guard.unwrap_or(&self.default_guard);
        if let Some(role) = self.find_role(name, guard).await? {
            return Ok(role);
        }
        let now = Self::now();
        let id: Option<i64> = db::query!(
            "INSERT INTO roles (name, guard_name, created_at, updated_at) VALUES ({name}, {guard}, {now}, {now}) RETURNING id"
        )
        .insert_returning_id()
        .await?;
        let id = id.ok_or_else(|| laravel::Error::msg("role insert returned no id"))?;
        self.find_role_by_id(id)
            .await?
            .ok_or_else(|| laravel::Error::msg("role row disappeared after insert"))
    }

    /// Create a permission, or return the existing one with the same
    /// name/guard.
    pub async fn create_permission(
        &self,
        name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<Permission> {
        validate_name(name, "permission")?;
        let guard = guard.unwrap_or(&self.default_guard);
        if let Some(permission) = self.find_permission(name, guard).await? {
            return Ok(permission);
        }
        let now = Self::now();
        let id: Option<i64> = db::query!(
            "INSERT INTO permissions (name, guard_name, created_at, updated_at) VALUES ({name}, {guard}, {now}, {now}) RETURNING id"
        )
        .insert_returning_id()
        .await?;
        let id = id.ok_or_else(|| laravel::Error::msg("permission insert returned no id"))?;
        self.find_permission_by_id(id)
            .await?
            .ok_or_else(|| laravel::Error::msg("permission row disappeared after insert"))
    }

    pub async fn find_role(&self, name: &str, guard: &str) -> laravel::Result<Option<Role>> {
        db::query!(
            "SELECT id, name, guard_name, created_at, updated_at FROM roles WHERE name = {name} AND guard_name = {guard}"
        )
        .select_one_as()
        .await
    }

    pub async fn find_permission(
        &self,
        name: &str,
        guard: &str,
    ) -> laravel::Result<Option<Permission>> {
        db::query!(
            "SELECT id, name, guard_name, created_at, updated_at FROM permissions WHERE name = {name} AND guard_name = {guard}"
        )
        .select_one_as()
        .await
    }

    async fn find_role_by_id(&self, id: i64) -> laravel::Result<Option<Role>> {
        db::query!("SELECT id, name, guard_name, created_at, updated_at FROM roles WHERE id = {id}")
            .select_one_as()
            .await
    }

    async fn find_permission_by_id(&self, id: i64) -> laravel::Result<Option<Permission>> {
        db::query!(
            "SELECT id, name, guard_name, created_at, updated_at FROM permissions WHERE id = {id}"
        )
        .select_one_as()
        .await
    }

    pub async fn roles(&self) -> laravel::Result<Vec<Role>> {
        db::query!("SELECT id, name, guard_name, created_at, updated_at FROM roles ORDER BY name")
            .select_as::<Role>()
            .await
    }

    pub async fn permissions(&self) -> laravel::Result<Vec<Permission>> {
        db::query!(
            "SELECT id, name, guard_name, created_at, updated_at FROM permissions ORDER BY name"
        )
        .select_as::<Permission>()
        .await
    }

    // -- assignment ----------------------------------------------------------

    /// Give a role to a model. Creates the role first if it doesn't exist.
    pub async fn give_role(
        &self,
        model_type: &str,
        model_id: i64,
        role_name: &str,
    ) -> laravel::Result<()> {
        let role = self.create_role(role_name, None).await?;
        let role_id = role.id;
        let existing: Option<i64> = db::query!(
            "SELECT role_id FROM model_has_roles WHERE role_id = {role_id} AND model_type = {model_type} AND model_id = {model_id}"
        )
        .scalar()
        .await?;
        if existing.is_none() {
            db::query!(
                "INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ({role_id}, {model_type}, {model_id})"
            )
            .insert()
            .await?;
        }
        self.forget_model(model_type, model_id);
        Ok(())
    }

    pub async fn revoke_role(
        &self,
        model_type: &str,
        model_id: i64,
        role_name: &str,
    ) -> laravel::Result<()> {
        let Some(role) = self.find_role(role_name, &self.default_guard).await? else {
            return Ok(());
        };
        let role_id = role.id;
        db::query!(
            "DELETE FROM model_has_roles WHERE role_id = {role_id} AND model_type = {model_type} AND model_id = {model_id}"
        )
        .delete()
        .await?;
        self.forget_model(model_type, model_id);
        Ok(())
    }

    /// Replace a model's roles with exactly this set.
    pub async fn sync_roles(
        &self,
        model_type: &str,
        model_id: i64,
        roles: &[&str],
    ) -> laravel::Result<()> {
        db::query!(
            "DELETE FROM model_has_roles WHERE model_type = {model_type} AND model_id = {model_id}"
        )
        .delete()
        .await?;
        for role in roles {
            self.give_role(model_type, model_id, role).await?;
        }
        self.forget_model(model_type, model_id);
        Ok(())
    }

    /// Give a permission directly to a model. Creates it first if needed.
    pub async fn give_permission(
        &self,
        model_type: &str,
        model_id: i64,
        permission_name: &str,
    ) -> laravel::Result<()> {
        let permission = self.create_permission(permission_name, None).await?;
        let permission_id = permission.id;
        let existing: Option<i64> = db::query!(
            "SELECT permission_id FROM model_has_permissions WHERE permission_id = {permission_id} AND model_type = {model_type} AND model_id = {model_id}"
        )
        .scalar()
        .await?;
        if existing.is_none() {
            db::query!(
                "INSERT INTO model_has_permissions (permission_id, model_type, model_id) VALUES ({permission_id}, {model_type}, {model_id})"
            )
            .insert()
            .await?;
        }
        self.forget_model(model_type, model_id);
        Ok(())
    }

    pub async fn revoke_permission(
        &self,
        model_type: &str,
        model_id: i64,
        permission_name: &str,
    ) -> laravel::Result<()> {
        let Some(permission) = self
            .find_permission(permission_name, &self.default_guard)
            .await?
        else {
            return Ok(());
        };
        let permission_id = permission.id;
        db::query!(
            "DELETE FROM model_has_permissions WHERE permission_id = {permission_id} AND model_type = {model_type} AND model_id = {model_id}"
        )
        .delete()
        .await?;
        self.forget_model(model_type, model_id);
        Ok(())
    }

    /// Replace a model's direct permissions with exactly this set.
    pub async fn sync_permissions(
        &self,
        model_type: &str,
        model_id: i64,
        permissions: &[&str],
    ) -> laravel::Result<()> {
        db::query!("DELETE FROM model_has_permissions WHERE model_type = {model_type} AND model_id = {model_id}")
            .delete()
            .await?;
        for permission in permissions {
            self.give_permission(model_type, model_id, permission)
                .await?;
        }
        self.forget_model(model_type, model_id);
        Ok(())
    }

    /// Attach a permission to a role. Creates both first if needed.
    pub async fn assign_permission_to_role(
        &self,
        role_name: &str,
        permission_name: &str,
    ) -> laravel::Result<()> {
        let role = self.create_role(role_name, None).await?;
        let permission = self.create_permission(permission_name, None).await?;
        let (role_id, permission_id) = (role.id, permission.id);
        let existing: Option<i64> = db::query!(
            "SELECT role_id FROM role_has_permissions WHERE role_id = {role_id} AND permission_id = {permission_id}"
        )
        .scalar()
        .await?;
        if existing.is_none() {
            db::query!(
                "INSERT INTO role_has_permissions (role_id, permission_id) VALUES ({role_id}, {permission_id})"
            )
            .insert()
            .await?;
        }
        self.forget_all();
        Ok(())
    }

    pub async fn revoke_permission_from_role(
        &self,
        role_name: &str,
        permission_name: &str,
    ) -> laravel::Result<()> {
        let (Some(role), Some(permission)) = (
            self.find_role(role_name, &self.default_guard).await?,
            self.find_permission(permission_name, &self.default_guard)
                .await?,
        ) else {
            return Ok(());
        };
        let (role_id, permission_id) = (role.id, permission.id);
        db::query!("DELETE FROM role_has_permissions WHERE role_id = {role_id} AND permission_id = {permission_id}")
            .delete()
            .await?;
        self.forget_all();
        Ok(())
    }

    // -- lookup --------------------------------------------------------------

    pub async fn roles_of(&self, model_type: &str, model_id: i64) -> laravel::Result<Vec<Role>> {
        db::query!(
            "SELECT r.id, r.name, r.guard_name, r.created_at, r.updated_at FROM roles r JOIN model_has_roles mhr ON mhr.role_id = r.id WHERE mhr.model_type = {model_type} AND mhr.model_id = {model_id} ORDER BY r.name"
        )
        .select_as::<Role>()
        .await
    }

    /// A model's permissions: direct ones plus those inherited through its
    /// roles. Results are cached per model until a write clears them.
    pub async fn permissions_of(
        &self,
        model_type: &str,
        model_id: i64,
    ) -> laravel::Result<Vec<Permission>> {
        {
            let cache = self.cache.read().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = cache.get(&(model_type.to_string(), model_id)) {
                return Ok(cached.clone());
            }
        }
        let permissions = db::query!(
            "SELECT p.id, p.name, p.guard_name, p.created_at, p.updated_at FROM permissions p WHERE p.id IN (SELECT permission_id FROM model_has_permissions WHERE model_type = {model_type} AND model_id = {model_id} UNION SELECT rhp.permission_id FROM role_has_permissions rhp JOIN model_has_roles mhr ON mhr.role_id = rhp.role_id WHERE mhr.model_type = {model_type} AND mhr.model_id = {model_id}) ORDER BY p.name"
        )
        .select_as::<Permission>()
        .await?;
        self.cache
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .insert((model_type.to_string(), model_id), permissions.clone());
        Ok(permissions)
    }

    // -- checks --------------------------------------------------------------

    pub async fn has_role(
        &self,
        model_type: &str,
        model_id: i64,
        role: &str,
    ) -> laravel::Result<bool> {
        Ok(self
            .roles_of(model_type, model_id)
            .await?
            .iter()
            .any(|r| r.name == role))
    }

    pub async fn has_any_role(
        &self,
        model_type: &str,
        model_id: i64,
        roles: &[&str],
    ) -> laravel::Result<bool> {
        Ok(self
            .roles_of(model_type, model_id)
            .await?
            .iter()
            .any(|r| roles.contains(&r.name.as_str())))
    }

    pub async fn has_all_roles(
        &self,
        model_type: &str,
        model_id: i64,
        roles: &[&str],
    ) -> laravel::Result<bool> {
        let mine = self.roles_of(model_type, model_id).await?;
        Ok(roles
            .iter()
            .all(|role| mine.iter().any(|r| &r.name == role)))
    }

    /// Whether the model has a permission, directly or through a role.
    pub async fn has_permission(
        &self,
        model_type: &str,
        model_id: i64,
        permission: &str,
    ) -> laravel::Result<bool> {
        Ok(self
            .permissions_of(model_type, model_id)
            .await?
            .iter()
            .any(|p| p.name == permission))
    }

    /// Alias of `has_permission`, matching Spatie's `can`.
    pub async fn can(
        &self,
        model_type: &str,
        model_id: i64,
        permission: &str,
    ) -> laravel::Result<bool> {
        self.has_permission(model_type, model_id, permission).await
    }

    pub async fn has_any_permission(
        &self,
        model_type: &str,
        model_id: i64,
        permissions: &[&str],
    ) -> laravel::Result<bool> {
        Ok(self
            .permissions_of(model_type, model_id)
            .await?
            .iter()
            .any(|p| permissions.contains(&p.name.as_str())))
    }

    // -- cache ----------------------------------------------------------------

    fn forget_model(&self, model_type: &str, model_id: i64) {
        self.cache
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(model_type.to_string(), model_id));
    }

    fn forget_all(&self) {
        self.cache
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Clear the cached permissions (after out-of-band database changes).
    pub fn forget_cached_permissions(&self) {
        self.forget_all();
    }
}

/// Role / permission names must be non-empty, at most 255 chars, and free
/// of control characters. Empty names used to slip into the database and
/// then match nothing useful in `has_role` / `can` checks.
fn validate_name(name: &str, kind: &str) -> laravel::Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(laravel::Error::msg(format!("{kind} name must not be empty")));
    }
    if name.len() > 255 {
        return Err(laravel::Error::msg(format!(
            "{kind} name must be at most 255 characters"
        )));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(laravel::Error::msg(format!(
            "{kind} name must not contain control characters"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod name_tests {
    use super::validate_name;

    #[test]
    fn rejects_empty_and_control_names() {
        assert!(validate_name("", "role").is_err());
        assert!(validate_name("   ", "role").is_err());
        assert!(validate_name("ok\nname", "permission").is_err());
        assert!(validate_name("editor", "role").is_ok());
    }

    #[test]
    fn rejects_overlong_names() {
        let long = "a".repeat(256);
        assert!(validate_name(&long, "role").is_err());
        assert!(validate_name(&"a".repeat(255), "role").is_ok());
    }
}
