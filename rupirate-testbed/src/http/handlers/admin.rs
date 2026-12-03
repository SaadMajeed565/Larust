use laravel::auth::Authenticated;
use laravel::prelude::*;
use laravel::view::View;
use rupirate_activitylog::ActivityLogger;
use rupirate_analytics::{Analytics, AnalyticsPeriod};
use rupirate_mailcoach_sdk::Mailcoach;
use rupirate_schedule_monitor::ScheduleMonitor;
use rupirate_settings::Settings;
use serde::Serialize;
use serde_json::json;

use crate::models::User;

/// Admin dashboard: settings snapshot, recent activity, schedule-monitor issues.
pub async fn dashboard(
    Authenticated(user): Authenticated<User>,
    settings: Inject<Settings>,
    logger: Inject<ActivityLogger>,
    monitor: Inject<ScheduleMonitor>,
) -> laravel::Result<View> {
    let site_name = settings
        .get_or("site.name", "Rupirate Testbed".to_string())
        .await?;
    let activity = logger.all(25).await?;
    let issues: Vec<String> = monitor.check().iter().map(|i| i.describe()).collect();
    Ok(view("admin.dashboard", data! { user, site_name, activity, issues }))
}

/// Analytics page: 7-day visitors/page views from the (mock) GA4 server.
pub async fn analytics(
    analytics: Inject<Analytics>,
) -> laravel::Result<View> {
    let period = AnalyticsPeriod::days(7);
    let (visitors, page_views) = analytics
        .fetch_total_visitors_and_page_views(&period)
        .await?;
    let pages = analytics
        .fetch_most_visited_pages(&period, 10)
        .await?;
    Ok(view("admin.analytics", data! { visitors, page_views, pages }))
}

/// One settings row for the settings view. MiniJinja cannot unpack a
/// HashMap in `{% for key, value in all %}` (M20: the page 500'd), so the
/// handler passes a sorted Vec of rows instead.
#[derive(Serialize)]
struct SettingRow {
    key: String,
    value: String,
}

/// Settings page (read-only view of all stored settings).
pub async fn settings_page(settings: Inject<Settings>) -> laravel::Result<View> {
    let all = settings.all().await?;
    let mut rows: Vec<SettingRow> = all
        .into_iter()
        .map(|(key, value)| SettingRow {
            key,
            value: value
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| value.to_string()),
        })
        .collect();
    rows.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(view("admin.settings", data! { rows }))
}

/// Mailcoach email lists via the SDK (mock Mailcoach server on 127.0.0.1:18081).
pub async fn mailcoach_lists(
    mailcoach: Inject<Mailcoach>,
) -> laravel::Result<Json<serde_json::Value>> {
    let lists = mailcoach.email_lists().await?;
    Ok(Json(json!({ "lists": lists.data })))
}
