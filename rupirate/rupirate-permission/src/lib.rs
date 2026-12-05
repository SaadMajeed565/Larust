//! Permission: database-backed roles and permissions.
//!
//! A `Permissions` service in the shape of Spatie Permission: create roles
//! and permissions, assign them to any model (by type + id), inherit
//! permissions through roles, and check them with `has_role` /
//! `has_permission` / `can`.

pub mod commands;
pub mod config;
pub mod middleware;
pub mod model_id;
pub mod permissions;
pub mod provider;
pub mod roles;
pub mod teams;
pub mod wildcard;

pub use config::PermissionConfig;
pub use middleware::{RequirePermission, RequireRole, RequireRoleOrPermission};
pub use model_id::ModelId;
pub use permissions::Permissions;
pub use provider::PermissionServiceProvider;
pub use roles::{Permission, Role};
pub use teams::{
    clear_permissions_team_id, get_permissions_team_id, set_permissions_team_id, SetTeam,
    TeamSource,
};
pub use wildcard::wildcard_implies;
