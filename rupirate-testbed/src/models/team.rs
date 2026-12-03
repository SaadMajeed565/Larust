use laravel::model::{BelongsTo, HasMany, model};
use laravel::time::Timestamp;

use crate::models::{Post, User};

#[model]
pub struct Team {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub owner_id: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[belongs_to]
    pub owner: BelongsTo<User>,
    #[has_many]
    pub posts: HasMany<Post>,
}

/// Pivot table is `team_user` (Laravel pivot convention), not the
/// `team_users` the derive would infer from the struct name.
#[model(table = "team_user")]
pub struct TeamUser {
    pub id: i64,
    pub team_id: i64,
    pub user_id: i64,
    pub role: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    #[belongs_to]
    pub team: BelongsTo<Team>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}
