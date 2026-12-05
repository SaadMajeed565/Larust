//! Role and permission rows.

/// A role, e.g. `admin` or `editor`. Roles group permissions and are
/// assigned to models (usually users).
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::db::FromRow,
)]
pub struct Role {
    pub id: i64,
    pub name: String,
    pub guard_name: String,
    /// The team this role belongs to, when teams are enabled: `None`
    /// is a global role (shared by every team), `Some(id)` is a team
    /// role. Always `None` when teams are off.
    pub team_id: Option<i64>,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}

/// A single permission, e.g. `edit posts`. Permissions are assigned
/// directly to models or to roles.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::db::FromRow,
)]
pub struct Permission {
    pub id: i64,
    pub name: String,
    pub guard_name: String,
    pub created_at: laravel::time::Timestamp,
    pub updated_at: laravel::time::Timestamp,
}
