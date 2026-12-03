//! Permission — database-backed roles and permissions.
//!
//! A `Permissions` service in the shape of Spatie Permission: create roles
//! and permissions, assign them to any model (by type + id), inherit
//! permissions through roles, and check them with `has_role` /
//! `has_permission` / `can`.

pub mod commands;
pub mod config;
pub mod permissions;
pub mod provider;
pub mod roles;

pub use config::PermissionConfig;
pub use permissions::Permissions;
pub use provider::PermissionServiceProvider;
pub use roles::{Permission, Role};
