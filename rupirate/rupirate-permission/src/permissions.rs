//! The permissions service: roles, permissions, and checks.
//!
//! Models are identified by (`model_type`, `model_id`) — e.g. `("user", 42)` —
//! so any model can hold roles and permissions without the package
//! knowing about the app's model types.
//!
//! # Guards
//!
//! Every role and permission belongs to a guard (`web`, `api`, …). Assignment
//! and check helpers take an optional guard and default to
//! [`PermissionConfig::default_guard`](crate::PermissionConfig::default_guard).
//! A `web` role named `admin` is never the same as an `api` role named `admin`.
//!
//! # Cache
//!
//! Permission lookups are cached **in-process only**. A revoke on instance A
//! does not clear instance B — call `permission:cache-reset` (or
//! [`Permissions::forget_cached_permissions`]) on every instance after
//! out-of-band changes, or disable caching at the load balancer sticky
//! session / single-instance level. This is intentional for v0.1; a shared
//! cache store is a later addition.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use laravel::db;

use crate::config::PermissionConfig;
use crate::roles::{Permission, Role};

/// Soft cap on cached models. Past this the whole cache is dropped so a
/// long-lived process cannot grow unboundedly.
const MAX_CACHE_ENTRIES: usize = 10_000;

/// Database-backed roles and permissions, in the shape of Spatie
/// Permission: `give_role`, `has_role`, `has_permission` (`can`), direct
/// permissions, and permissions inherited through roles.
pub struct Permissions {
    default_guard: String,
    create_on_assign: bool,
    /// Cached permissions per (model_type, model_id, guard).
    cache: RwLock<HashMap<(String, i64, String), Vec<Permission>>>,
    /// Bumped on every write so a stale `permissions_of` load cannot
    /// re-insert after a concurrent revoke cleared the entry.
    generation: AtomicU64,
}

impl Permissions {
    pub fn new(default_guard: impl Into<String>) -> Self {
        Self::with_options(default_guard, false)
    }

    /// Build from package config.
    pub fn from_config(config: &PermissionConfig) -> Self {
        Self::with_options(config.default_guard.clone(), config.create_on_assign)
    }

    pub fn with_options(default_guard: impl Into<String>, create_on_assign: bool) -> Self {
        Self {
            default_guard: default_guard.into(),
            create_on_assign,
            cache: RwLock::new(HashMap::new()),
            generation: AtomicU64::new(0),
        }
    }

    pub fn default_guard(&self) -> &str {
        &self.default_guard
    }

    fn guard<'a>(&'a self, guard: Option<&'a str>) -> &'a str {
        guard.unwrap_or(&self.default_guard)
    }

    fn now() -> laravel::time::Timestamp {
        laravel::now().timestamp()
    }

    // -- roles & permissions ------------------------------------------------

    /// Create a role, or return the existing one with the same name/guard.
    ///
    /// Concurrent creates race on the unique `(name, guard_name)` index; the
    /// loser re-reads and returns the winner's row instead of erroring.
    pub async fn create_role(&self, name: &str, guard: Option<&str>) -> laravel::Result<Role> {
        let name = normalize_name(name, "role")?;
        let guard = self.guard(guard);
        if let Some(role) = self.find_role(&name, guard).await? {
            return Ok(role);
        }
        let now = Self::now();
        match db::query!(
            "INSERT INTO roles (name, guard_name, created_at, updated_at) VALUES ({name}, {guard}, {now}, {now}) RETURNING id"
        )
        .insert_returning_id()
        .await
        {
            Ok(Some(id)) => self
                .find_role_by_id(id)
                .await?
                .ok_or_else(|| laravel::Error::msg("role row disappeared after insert")),
            Ok(None) => Err(laravel::Error::msg("role insert returned no id")),
            Err(error) => {
                // Unique violation from a concurrent create — return the row.
                if let Some(role) = self.find_role(&name, guard).await? {
                    Ok(role)
                } else {
                    Err(error)
                }
            }
        }
    }

    /// Create a permission, or return the existing one with the same
    /// name/guard. Same concurrent-create handling as [`create_role`].
    pub async fn create_permission(
        &self,
        name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<Permission> {
        let name = normalize_name(name, "permission")?;
        let guard = self.guard(guard);
        if let Some(permission) = self.find_permission(&name, guard).await? {
            return Ok(permission);
        }
        let now = Self::now();
        match db::query!(
            "INSERT INTO permissions (name, guard_name, created_at, updated_at) VALUES ({name}, {guard}, {now}, {now}) RETURNING id"
        )
        .insert_returning_id()
        .await
        {
            Ok(Some(id)) => self
                .find_permission_by_id(id)
                .await?
                .ok_or_else(|| laravel::Error::msg("permission row disappeared after insert")),
            Ok(None) => Err(laravel::Error::msg("permission insert returned no id")),
            Err(error) => {
                if let Some(permission) = self.find_permission(&name, guard).await? {
                    Ok(permission)
                } else {
                    Err(error)
                }
            }
        }
    }

    /// Delete a role and (via FK cascade) its pivot rows. Returns whether
    /// a row was deleted.
    pub async fn delete_role(&self, name: &str, guard: Option<&str>) -> laravel::Result<bool> {
        let name = normalize_name(name, "role")?;
        let guard = self.guard(guard);
        let deleted = db::query!(
            "DELETE FROM roles WHERE name = {name} AND guard_name = {guard}"
        )
        .delete()
        .await?;
        if deleted > 0 {
            self.forget_all();
        }
        Ok(deleted > 0)
    }

    /// Delete a permission and (via FK cascade) its pivot rows.
    pub async fn delete_permission(
        &self,
        name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        let name = normalize_name(name, "permission")?;
        let guard = self.guard(guard);
        let deleted = db::query!(
            "DELETE FROM permissions WHERE name = {name} AND guard_name = {guard}"
        )
        .delete()
        .await?;
        if deleted > 0 {
            self.forget_all();
        }
        Ok(deleted > 0)
    }

    pub async fn find_role(&self, name: &str, guard: &str) -> laravel::Result<Option<Role>> {
        let name = normalize_name(name, "role")?;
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
        let name = normalize_name(name, "permission")?;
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

    async fn require_role(&self, name: &str, guard: &str) -> laravel::Result<Role> {
        let name = normalize_name(name, "role")?;
        if self.create_on_assign {
            return self.create_role(&name, Some(guard)).await;
        }
        self.find_role(&name, guard)
            .await?
            .ok_or_else(|| laravel::Error::msg(format!("role `{name}` does not exist for guard `{guard}`")))
    }

    async fn require_permission(&self, name: &str, guard: &str) -> laravel::Result<Permission> {
        let name = normalize_name(name, "permission")?;
        if self.create_on_assign {
            return self.create_permission(&name, Some(guard)).await;
        }
        self.find_permission(&name, guard).await?.ok_or_else(|| {
            laravel::Error::msg(format!(
                "permission `{name}` does not exist for guard `{guard}`"
            ))
        })
    }

    // -- assignment ----------------------------------------------------------

    /// Give a role to a model. By default the role must already exist
    /// (`PERMISSION_CREATE_ON_ASSIGN=false`); set that flag to recreate
    /// Spatie's old auto-create behaviour.
    pub async fn give_role(
        &self,
        model_type: &str,
        model_id: i64,
        role_name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<()> {
        let guard = self.guard(guard);
        let role_name = normalize_name(role_name, "role")?;
        let role = self.require_role(&role_name, guard).await?;
        let role_id = role.id;
        // Primary key on the pivot makes duplicates impossible; treat a
        // unique-violation as "already assigned".
        if let Err(error) = db::query!(
            "INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ({role_id}, {model_type}, {model_id})"
        )
        .insert()
        .await
        {
            let exists: Option<i64> = db::query!(
                "SELECT role_id FROM model_has_roles WHERE role_id = {role_id} AND model_type = {model_type} AND model_id = {model_id}"
            )
            .scalar()
            .await?;
            if exists.is_none() {
                return Err(error);
            }
        }
        self.forget_model(model_type, model_id, guard);
        Ok(())
    }

    pub async fn revoke_role(
        &self,
        model_type: &str,
        model_id: i64,
        role_name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<()> {
        let guard = self.guard(guard);
        let Some(role) = self.find_role(role_name, guard).await? else {
            return Ok(());
        };
        let role_id = role.id;
        db::query!(
            "DELETE FROM model_has_roles WHERE role_id = {role_id} AND model_type = {model_type} AND model_id = {model_id}"
        )
        .delete()
        .await?;
        self.forget_model(model_type, model_id, guard);
        Ok(())
    }

    /// Replace a model's roles for `guard` with exactly this set, inside
    /// one transaction so a mid-loop failure cannot leave a partial set.
    pub async fn sync_roles(
        &self,
        model_type: &str,
        model_id: i64,
        roles: &[&str],
        guard: Option<&str>,
    ) -> laravel::Result<()> {
        let guard = self.guard(guard);
        // Resolve first so a missing name fails before we delete anything.
        let mut role_ids = Vec::with_capacity(roles.len());
        for name in roles {
            let name = normalize_name(name, "role")?;
            role_ids.push(self.require_role(&name, guard).await?.id);
        }
        let guard = guard.to_owned();

        db::transaction(async |_tx| {
            // Remove only roles of this guard, leaving other guards alone.
            db::query!(
                "DELETE FROM model_has_roles WHERE model_type = {model_type} AND model_id = {model_id} AND role_id IN (SELECT id FROM roles WHERE guard_name = {guard})"
            )
            .delete()
            .await?;

            for role_id in &role_ids {
                db::query!(
                    "INSERT INTO model_has_roles (role_id, model_type, model_id) VALUES ({role_id}, {model_type}, {model_id})"
                )
                .insert()
                .await?;
            }
            Ok(())
        })
        .await?;

        self.forget_model(model_type, model_id, &guard);
        Ok(())
    }

    /// Give a permission directly to a model.
    pub async fn give_permission(
        &self,
        model_type: &str,
        model_id: i64,
        permission_name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<()> {
        let guard = self.guard(guard);
        let permission_name = normalize_name(permission_name, "permission")?;
        let permission = self.require_permission(&permission_name, guard).await?;
        let permission_id = permission.id;
        if let Err(error) = db::query!(
            "INSERT INTO model_has_permissions (permission_id, model_type, model_id) VALUES ({permission_id}, {model_type}, {model_id})"
        )
        .insert()
        .await
        {
            let exists: Option<i64> = db::query!(
                "SELECT permission_id FROM model_has_permissions WHERE permission_id = {permission_id} AND model_type = {model_type} AND model_id = {model_id}"
            )
            .scalar()
            .await?;
            if exists.is_none() {
                return Err(error);
            }
        }
        self.forget_model(model_type, model_id, guard);
        Ok(())
    }

    pub async fn revoke_permission(
        &self,
        model_type: &str,
        model_id: i64,
        permission_name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<()> {
        let guard = self.guard(guard);
        let Some(permission) = self.find_permission(permission_name, guard).await? else {
            return Ok(());
        };
        let permission_id = permission.id;
        db::query!(
            "DELETE FROM model_has_permissions WHERE permission_id = {permission_id} AND model_type = {model_type} AND model_id = {model_id}"
        )
        .delete()
        .await?;
        self.forget_model(model_type, model_id, guard);
        Ok(())
    }

    /// Replace a model's direct permissions for `guard` with exactly this
    /// set, inside one transaction.
    pub async fn sync_permissions(
        &self,
        model_type: &str,
        model_id: i64,
        permissions: &[&str],
        guard: Option<&str>,
    ) -> laravel::Result<()> {
        let guard = self.guard(guard);
        let mut permission_ids = Vec::with_capacity(permissions.len());
        for name in permissions {
            let name = normalize_name(name, "permission")?;
            permission_ids.push(self.require_permission(&name, guard).await?.id);
        }
        let guard = guard.to_owned();

        db::transaction(async |_tx| {
            db::query!(
                "DELETE FROM model_has_permissions WHERE model_type = {model_type} AND model_id = {model_id} AND permission_id IN (SELECT id FROM permissions WHERE guard_name = {guard})"
            )
            .delete()
            .await?;

            for permission_id in &permission_ids {
                db::query!(
                    "INSERT INTO model_has_permissions (permission_id, model_type, model_id) VALUES ({permission_id}, {model_type}, {model_id})"
                )
                .insert()
                .await?;
            }
            Ok(())
        })
        .await?;

        self.forget_model(model_type, model_id, &guard);
        Ok(())
    }

    /// Attach a permission to a role. Both must share the same guard.
    pub async fn assign_permission_to_role(
        &self,
        role_name: &str,
        permission_name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<()> {
        let guard = self.guard(guard);
        let role_name = normalize_name(role_name, "role")?;
        let permission_name = normalize_name(permission_name, "permission")?;
        let role = self.require_role(&role_name, guard).await?;
        let permission = self.require_permission(&permission_name, guard).await?;
        if role.guard_name != permission.guard_name {
            return Err(laravel::Error::msg(format!(
                "role `{role_name}` (guard `{}`) and permission `{permission_name}` (guard `{}`) must use the same guard",
                role.guard_name, permission.guard_name
            )));
        }
        let (role_id, permission_id) = (role.id, permission.id);
        if let Err(error) = db::query!(
            "INSERT INTO role_has_permissions (role_id, permission_id) VALUES ({role_id}, {permission_id})"
        )
        .insert()
        .await
        {
            let exists: Option<i64> = db::query!(
                "SELECT role_id FROM role_has_permissions WHERE role_id = {role_id} AND permission_id = {permission_id}"
            )
            .scalar()
            .await?;
            if exists.is_none() {
                return Err(error);
            }
        }
        self.forget_all();
        Ok(())
    }

    pub async fn revoke_permission_from_role(
        &self,
        role_name: &str,
        permission_name: &str,
        guard: Option<&str>,
    ) -> laravel::Result<()> {
        let guard = self.guard(guard);
        let (Some(role), Some(permission)) = (
            self.find_role(role_name, guard).await?,
            self.find_permission(permission_name, guard).await?,
        ) else {
            return Ok(());
        };
        let (role_id, permission_id) = (role.id, permission.id);
        db::query!(
            "DELETE FROM role_has_permissions WHERE role_id = {role_id} AND permission_id = {permission_id}"
        )
        .delete()
        .await?;
        self.forget_all();
        Ok(())
    }

    // -- lookup --------------------------------------------------------------

    /// Roles assigned to the model for `guard` (default guard when `None`).
    pub async fn roles_of(
        &self,
        model_type: &str,
        model_id: i64,
        guard: Option<&str>,
    ) -> laravel::Result<Vec<Role>> {
        let guard = self.guard(guard);
        db::query!(
            "SELECT r.id, r.name, r.guard_name, r.created_at, r.updated_at FROM roles r JOIN model_has_roles mhr ON mhr.role_id = r.id WHERE mhr.model_type = {model_type} AND mhr.model_id = {model_id} AND r.guard_name = {guard} ORDER BY r.name"
        )
        .select_as::<Role>()
        .await
    }

    /// A model's permissions for `guard`: direct ones plus those inherited
    /// through its roles. Results are cached per model+guard until a write
    /// clears them.
    pub async fn permissions_of(
        &self,
        model_type: &str,
        model_id: i64,
        guard: Option<&str>,
    ) -> laravel::Result<Vec<Permission>> {
        let guard = self.guard(guard);
        let key = (model_type.to_string(), model_id, guard.to_string());
        {
            let cache = self.cache.read().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = cache.get(&key) {
                return Ok(cached.clone());
            }
        }
        let generation = self.generation.load(Ordering::Acquire);
        let permissions = db::query!(
            "SELECT p.id, p.name, p.guard_name, p.created_at, p.updated_at FROM permissions p WHERE p.guard_name = {guard} AND p.id IN (SELECT permission_id FROM model_has_permissions WHERE model_type = {model_type} AND model_id = {model_id} UNION SELECT rhp.permission_id FROM role_has_permissions rhp JOIN model_has_roles mhr ON mhr.role_id = rhp.role_id JOIN roles r ON r.id = mhr.role_id WHERE mhr.model_type = {model_type} AND mhr.model_id = {model_id} AND r.guard_name = {guard}) ORDER BY p.name"
        )
        .select_as::<Permission>()
        .await?;

        let mut cache = self.cache.write().unwrap_or_else(|e| e.into_inner());
        // If a write bumped the generation while we were querying, do not
        // put the stale snapshot back.
        if self.generation.load(Ordering::Acquire) == generation {
            if cache.len() >= MAX_CACHE_ENTRIES {
                cache.clear();
            }
            cache.insert(key, permissions.clone());
        }
        Ok(permissions)
    }

    // -- checks --------------------------------------------------------------

    pub async fn has_role(
        &self,
        model_type: &str,
        model_id: i64,
        role: &str,
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        let role = normalize_name(role, "role")?;
        Ok(self
            .roles_of(model_type, model_id, guard)
            .await?
            .iter()
            .any(|r| r.name == role))
    }

    pub async fn has_any_role(
        &self,
        model_type: &str,
        model_id: i64,
        roles: &[&str],
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        let roles: Vec<String> = roles
            .iter()
            .map(|name| normalize_name(name, "role"))
            .collect::<laravel::Result<_>>()?;
        Ok(self
            .roles_of(model_type, model_id, guard)
            .await?
            .iter()
            .any(|r| roles.iter().any(|wanted| wanted == &r.name)))
    }

    /// `true` when the model has every listed role. An empty list is
    /// vacuously true (every element of ∅ is held).
    pub async fn has_all_roles(
        &self,
        model_type: &str,
        model_id: i64,
        roles: &[&str],
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        let roles: Vec<String> = roles
            .iter()
            .map(|name| normalize_name(name, "role"))
            .collect::<laravel::Result<_>>()?;
        let mine = self.roles_of(model_type, model_id, guard).await?;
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
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        let permission = normalize_name(permission, "permission")?;
        Ok(self
            .permissions_of(model_type, model_id, guard)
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
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        self.has_permission(model_type, model_id, permission, guard)
            .await
    }

    pub async fn has_any_permission(
        &self,
        model_type: &str,
        model_id: i64,
        permissions: &[&str],
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        let permissions: Vec<String> = permissions
            .iter()
            .map(|name| normalize_name(name, "permission"))
            .collect::<laravel::Result<_>>()?;
        Ok(self
            .permissions_of(model_type, model_id, guard)
            .await?
            .iter()
            .any(|p| permissions.iter().any(|wanted| wanted == &p.name)))
    }

    /// `true` when the model has every listed permission. An empty list is
    /// vacuously true.
    pub async fn has_all_permissions(
        &self,
        model_type: &str,
        model_id: i64,
        permissions: &[&str],
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        let permissions: Vec<String> = permissions
            .iter()
            .map(|name| normalize_name(name, "permission"))
            .collect::<laravel::Result<_>>()?;
        let mine = self.permissions_of(model_type, model_id, guard).await?;
        Ok(permissions
            .iter()
            .all(|permission| mine.iter().any(|p| &p.name == permission)))
    }

    /// Direct permissions only (not inherited through roles).
    pub async fn has_direct_permission(
        &self,
        model_type: &str,
        model_id: i64,
        permission: &str,
        guard: Option<&str>,
    ) -> laravel::Result<bool> {
        let guard = self.guard(guard);
        let Some(row) = self.find_permission(permission, guard).await? else {
            return Ok(false);
        };
        let permission_id = row.id;
        let found: Option<i64> = db::query!(
            "SELECT permission_id FROM model_has_permissions WHERE permission_id = {permission_id} AND model_type = {model_type} AND model_id = {model_id}"
        )
        .scalar()
        .await?;
        Ok(found.is_some())
    }

    // -- cache ----------------------------------------------------------------

    fn bump_generation(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    fn forget_model(&self, model_type: &str, model_id: i64, guard: &str) {
        self.bump_generation();
        self.cache
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&(model_type.to_string(), model_id, guard.to_string()));
    }

    fn forget_all(&self) {
        self.bump_generation();
        self.cache
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    /// Clear the cached permissions (after out-of-band database changes,
    /// or after a revoke on another process — this cache is in-process
    /// only and is **not** shared across instances).
    pub fn forget_cached_permissions(&self) {
        self.forget_all();
    }
}

/// Trim, reject empty / control / overlong names, and return the stored form.
fn normalize_name(name: &str, kind: &str) -> laravel::Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(laravel::Error::msg(format!("{kind} name must not be empty")));
    }
    if trimmed.chars().count() > 255 {
        return Err(laravel::Error::msg(format!(
            "{kind} name must be at most 255 characters"
        )));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(laravel::Error::msg(format!(
            "{kind} name must not contain control characters"
        )));
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod name_tests {
    use super::normalize_name;

    #[test]
    fn rejects_empty_and_control_names() {
        assert!(normalize_name("", "role").is_err());
        assert!(normalize_name("   ", "role").is_err());
        assert!(normalize_name("ok\nname", "permission").is_err());
        assert_eq!(normalize_name("editor", "role").unwrap(), "editor");
    }

    #[test]
    fn trims_and_counts_characters_not_bytes() {
        assert_eq!(normalize_name("  admin  ", "role").unwrap(), "admin");
        // 255 Unicode scalar values is allowed; 256 is not.
        let ok = "é".repeat(255);
        assert!(normalize_name(&ok, "role").is_ok());
        let long = "é".repeat(256);
        assert!(normalize_name(&long, "role").is_err());
    }
}
