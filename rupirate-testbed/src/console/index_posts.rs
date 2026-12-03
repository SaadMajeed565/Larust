use laravel::console::{Console, clap};

use crate::models::Post;

/// Bulk-index posts into Scout (Meilisearch) so `/api/search` returns real
/// results. The seed does not index (bulk insert skips it) and `search:index`
/// only creates the index + settings — documents must be pushed explicitly.
/// Defaults to 1000 posts; pass --limit 0 for all of them.
#[derive(clap::Parser)]
#[command(name = "testbed:index-posts")]
pub struct IndexPosts {
    /// How many posts to index (0 = all).
    #[arg(long, default_value_t = 1000)]
    limit: usize,
}

#[laravel::console::command]
impl IndexPosts {
    async fn handle(
        self,
        console: &mut Console,
        scout: laravel::container::Inject<rupirate_scout::Scout>,
    ) -> laravel::Result<()> {
        let mut query = Post::query().order_by(Post::id.asc());
        if self.limit > 0 {
            query = query.limit(self.limit as u64);
        }
        let posts = query.get().await?;
        let total = posts.len();
        for chunk in posts.chunks(500) {
            scout.index_records(chunk).await?;
        }
        console.success(&format!("indexed {total} posts into scout"));
        Ok(())
    }
}
