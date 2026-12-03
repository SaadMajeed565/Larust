# rupirate-analytics

Google Analytics 4 reporting, for Laravel Rust.
A port of `spatie/laravel-analytics`.

## Install

```toml
[dependencies]
rupirate-analytics = { path = "../rupirate/rupirate-analytics" }
```

> **Not on crates.io yet.** These crates are not published, so install from a local
> checkout of <https://github.com/SaadMajeed565/Larust> with the path dependency above
> (the path is relative to your app's `Cargo.toml`; the testbed, a sibling of the
> `rupirate/` checkout, uses exactly this form). A crates.io release comes only after
> the planned brand rename — until then the crate names will change, so do not publish
> anything that depends on them.


```rust
Application::configure().with_providers(|providers| {
    providers.add(rupirate_analytics::AnalyticsServiceProvider);
})
```

## Usage

```rust
use laravel::container::Inject;
use rupirate_analytics::{Analytics, AnalyticsPeriod};

let analytics = app.resolve::<Analytics>().await;

let daily = analytics
    .fetch_visitors_and_page_views(&AnalyticsPeriod::days(7))
    .await?;
// [DailyVisitors { date: "2026-12-01", visitors: 120, page_views: 340 }, ...]

let (visitors, page_views) = analytics
    .fetch_total_visitors_and_page_views(&AnalyticsPeriod::month())
    .await?;

let pages = analytics
    .fetch_most_visited_pages(&AnalyticsPeriod::days(30), 10)
    .await?;
// [PageVisit { path: "/pricing", title: "Pricing", views: 512 }, ...]

let referrers = analytics
    .fetch_top_referrers(&AnalyticsPeriod::days(30), 10)
    .await?;
// [Referrer { source: "google", sessions: 900 }, ...]
```

## Configuration

| Env | Default | Meaning |
|---|---|---|
| `ANALYTICS_PROPERTY_ID` | _(empty)_ | GA4 property id, e.g. `123456789` |
| `ANALYTICS_ACCESS_TOKEN` | _(empty)_ | GA4 Data API OAuth access token (service account or user OAuth) |
| `ANALYTICS_BASE_URL` | `https://analyticsdata.googleapis.com/v1beta` | Data API base URL (override to point at a test double) |

The package calls the GA4 Data API's `runReport` endpoint with the
access token as a bearer token. It fetches an access token from config
only — obtaining one from a Google service account (JWT grant) is the
app's job; see Google's service-account docs.
