//! Mailcoach SDK — a Mailcoach API client for Laravel Rust.
//!
//! A port of Spatie's `mailcoach-sdk-php`: manage email lists,
//! subscribers, campaigns, and automations through Mailcoach's REST API
//! (both Mailcoach Cloud and self-hosted Mailcoach v6+).

pub mod client;
pub mod config;
pub mod provider;
pub mod resources;

pub use client::Mailcoach;
pub use config::MailcoachSdkConfig;
pub use provider::MailcoachSdkServiceProvider;
pub use resources::{Campaign, EmailList, Paginated, Subscriber};
