//! Tags — attach tags to any model.
//!
//! Spatie `spatie/laravel-tags` style: tags live in a `tags` table,
//! taggings in a `taggables` table, and any model is taggable by its
//! (type, id) pair — no fixed list of parent types is needed.
//!
//! ```ignore
//! use rupirate_tags::{HasTags, TagService};
//!
//! // Attach by name (tags are created on demand):
//! service.attach_names("posts", post_id, &["rust", "laravel"], None).await?;
//!
//! // Replace a model's tags, reporting what changed:
//! let changes = service.sync_names("posts", post_id, &["rust"], None).await?;
//!
//! // On your own models:
//! impl HasTags for Post {
//!     fn taggable_type(&self) -> &'static str { "posts" }
//!     fn taggable_id(&self) -> i64 { self.id }
//! }
//! let tags = post.tags(&service).await?;
//! ```

pub mod commands;
pub mod config;
pub mod models;
pub mod provider;
pub mod stores;
pub mod tags;

pub use config::TagsConfig;
pub use models::Tag as TagModel;
pub use provider::TagsServiceProvider;
pub use stores::{DbTagStore, InMemoryTagStore};
pub use tags::{slugify, HasTags, SyncChanges, Tag, TagError, TagService, TagStore};
