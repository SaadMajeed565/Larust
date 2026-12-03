pub(crate) mod dispatch;
pub(crate) mod index_posts;
mod inspire;
pub(crate) mod seed;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("inspire").hourly();
    schedule.command("backup:run").daily();
    schedule.command("health:check").every_five_minutes();
    schedule.command("activitylog:clean").weekly();
    schedule.command("sanctum:prune-expired").daily();
    schedule.command("schedule-monitor:check").every_five_minutes();
}
