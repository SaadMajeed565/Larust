use laravel::console::{Console, clap};

use crate::jobs::{CrawlSite, ExportUsers, ImportSpreadsheet, SendDigest};

/// Dispatch one of each demo job (SendDigest, ExportUsers, CrawlSite,
/// ImportSpreadsheet) so `queue:work` has something to run. Run with:
/// `./target/debug/rupirate-testbed testbed:dispatch-demo` then
/// `./target/debug/rupirate-testbed queue:work --stop-when-empty`.
#[derive(clap::Parser)]
#[command(name = "testbed:dispatch-demo")]
pub struct DispatchDemo;

#[laravel::console::command]
impl DispatchDemo {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        SendDigest { user_id: 1 }.dispatch().await?;
        console.line("dispatched SendDigest for user 1");
        ExportUsers.dispatch().await?;
        console.line("dispatched ExportUsers");
        CrawlSite {
            start_url: "http://127.0.0.1:8000/blog".to_string(),
        }
        .dispatch()
        .await?;
        console.line("dispatched CrawlSite (http://127.0.0.1:8000/blog)");
        ImportSpreadsheet {
            path: "storage/app/fixtures/users.xlsx".to_string(),
        }
        .dispatch()
        .await?;
        console.line("dispatched ImportSpreadsheet (storage/app/fixtures/users.xlsx)");
        Ok(())
    }
}
