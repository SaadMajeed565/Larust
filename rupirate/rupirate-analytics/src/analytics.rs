//! The analytics service: Google Analytics 4 Data API reporting.

use laravel::http::client;
use laravel::time::ToSpan;
use serde_json::{json, Value};

use crate::period::AnalyticsPeriod;

/// Hard cap for GA4 `limit` so a typo cannot request unbounded rows.
const MAX_REPORT_ROWS: u32 = 10_000;
/// Default HTTP deadline for GA4 API calls.
const REQUEST_TIMEOUT_SECS: i64 = 30;

/// One day of visitors and page views.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DailyVisitors {
    /// Date in `YYYY-MM-DD`.
    pub date: String,
    pub visitors: u64,
    pub page_views: u64,
}

/// One of the most visited pages.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PageVisit {
    pub path: String,
    pub title: String,
    pub views: u64,
}

/// One top referrer.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Referrer {
    pub source: String,
    pub sessions: u64,
}

/// Google Analytics 4 reporting, in the shape of Spatie Analytics:
/// visitors and page views, most visited pages, top referrers.
///
/// Talks to the GA4 Data API (`runReport`) with an OAuth access token
/// from config. Point `base_url` at a test double to run it offline.
pub struct Analytics {
    property_id: String,
    access_token: String,
    base_url: String,
}

impl Analytics {
    pub fn new(
        property_id: impl Into<String>,
        access_token: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Self {
        Self {
            property_id: property_id.into(),
            access_token: access_token.into(),
            base_url: base_url.into(),
        }
    }

    fn check_configured(&self) -> laravel::Result<()> {
        if self.property_id.is_empty() {
            return Err(laravel::Error::msg(
                "Analytics property id is not configured (ANALYTICS_PROPERTY_ID)",
            ));
        }
        // GA4 property IDs are numeric. Reject anything else so a bad
        // config value cannot reshape the request URL path.
        if !self.property_id.chars().all(|c| c.is_ascii_digit()) {
            return Err(laravel::Error::msg(
                "Analytics property id must be numeric (ANALYTICS_PROPERTY_ID)",
            ));
        }
        if self.access_token.is_empty() {
            return Err(laravel::Error::msg(
                "Analytics access token is not configured (ANALYTICS_ACCESS_TOKEN)",
            ));
        }
        Ok(())
    }

    async fn run_report(&self, body: Value) -> laravel::Result<Value> {
        self.check_configured()?;
        let url = format!(
            "{}/properties/{}:runReport",
            self.base_url.trim_end_matches('/'),
            self.property_id
        );
        let response = client::post(url)
            .token(&self.access_token)
            .timeout(REQUEST_TIMEOUT_SECS.seconds())
            .json(body)
            .send()
            .await
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        let response = response
            .ensure_successful()
            .map_err(|e| laravel::Error::msg(e.to_string()))?;
        response
            .json::<Value>()
            .map_err(|e| laravel::Error::msg(e.to_string()))
    }

    /// Visitors and page views per day in the period.
    pub async fn fetch_visitors_and_page_views(
        &self,
        period: &AnalyticsPeriod,
    ) -> laravel::Result<Vec<DailyVisitors>> {
        let body = json!({
            "dateRanges": [{ "startDate": period.start_date, "endDate": period.end_date }],
            "dimensions": [{ "name": "date" }],
            "metrics": [{ "name": "activeUsers" }, { "name": "screenPageViews" }],
        });
        let report = self.run_report(body).await?;
        Ok(parse_daily_visitors(&report))
    }

    /// Total visitors and page views in the period.
    pub async fn fetch_total_visitors_and_page_views(
        &self,
        period: &AnalyticsPeriod,
    ) -> laravel::Result<(u64, u64)> {
        let daily = self.fetch_visitors_and_page_views(period).await?;
        Ok((
            daily.iter().map(|d| d.visitors).sum(),
            daily.iter().map(|d| d.page_views).sum(),
        ))
    }

    /// The most visited pages in the period, most views first.
    pub async fn fetch_most_visited_pages(
        &self,
        period: &AnalyticsPeriod,
        max_results: u32,
    ) -> laravel::Result<Vec<PageVisit>> {
        let limit = max_results.clamp(1, MAX_REPORT_ROWS);
        let body = json!({
            "dateRanges": [{ "startDate": period.start_date, "endDate": period.end_date }],
            "dimensions": [{ "name": "pagePath" }, { "name": "pageTitle" }],
            "metrics": [{ "name": "screenPageViews" }],
            "orderBys": [{ "metric": { "metricName": "screenPageViews" }, "desc": true }],
            "limit": limit.to_string(),
        });
        let report = self.run_report(body).await?;
        Ok(parse_page_visits(&report))
    }

    /// The top referrers in the period, most sessions first.
    pub async fn fetch_top_referrers(
        &self,
        period: &AnalyticsPeriod,
        max_results: u32,
    ) -> laravel::Result<Vec<Referrer>> {
        let limit = max_results.clamp(1, MAX_REPORT_ROWS);
        let body = json!({
            "dateRanges": [{ "startDate": period.start_date, "endDate": period.end_date }],
            "dimensions": [{ "name": "sessionSource" }],
            "metrics": [{ "name": "sessions" }],
            "orderBys": [{ "metric": { "metricName": "sessions" }, "desc": true }],
            "limit": limit.to_string(),
        });
        let report = self.run_report(body).await?;
        Ok(parse_referrers(&report))
    }
}

/// GA4 reports dates as `YYYYMMDD`; present them as `YYYY-MM-DD`.
fn ga_date(value: &str) -> String {
    if value.len() == 8 && value.bytes().all(|b| b.is_ascii_digit()) {
        format!("{}-{}-{}", &value[0..4], &value[4..6], &value[6..8])
    } else {
        value.to_string()
    }
}

fn metric(row: &Value, index: usize) -> u64 {
    row.get("metricValues")
        .and_then(|m| m.get(index))
        .and_then(|v| v.get("value"))
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
}

fn dimension(row: &Value, index: usize) -> String {
    row.get("dimensionValues")
        .and_then(|m| m.get(index))
        .and_then(|v| v.get("value"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// Parse a `runReport` response with `date` + `activeUsers` +
/// `screenPageViews` into daily rows.
pub fn parse_daily_visitors(report: &Value) -> Vec<DailyVisitors> {
    report
        .get("rows")
        .and_then(|r| r.as_array())
        .map(|rows| {
            rows.iter()
                .map(|row| DailyVisitors {
                    date: ga_date(&dimension(row, 0)),
                    visitors: metric(row, 0),
                    page_views: metric(row, 1),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parse a `runReport` response with `pagePath` + `pageTitle` +
/// `screenPageViews` into page rows.
pub fn parse_page_visits(report: &Value) -> Vec<PageVisit> {
    report
        .get("rows")
        .and_then(|r| r.as_array())
        .map(|rows| {
            rows.iter()
                .map(|row| PageVisit {
                    path: dimension(row, 0),
                    title: dimension(row, 1),
                    views: metric(row, 0),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parse a `runReport` response with `sessionSource` + `sessions` into
/// referrer rows.
pub fn parse_referrers(report: &Value) -> Vec<Referrer> {
    report
        .get("rows")
        .and_then(|r| r.as_array())
        .map(|rows| {
            rows.iter()
                .map(|row| Referrer {
                    source: dimension(row, 0),
                    sessions: metric(row, 0),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn daily_report() -> Value {
        json!({
            "rows": [
                { "dimensionValues": [{ "value": "20261201" }],
                  "metricValues": [{ "value": "120" }, { "value": "340" }] },
                { "dimensionValues": [{ "value": "20261202" }],
                  "metricValues": [{ "value": "98" }, { "value": "210" }] },
            ],
            "rowCount": 2,
        })
    }

    #[test]
    fn parses_daily_visitors_and_reformats_dates() {
        let rows = parse_daily_visitors(&daily_report());
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0],
            DailyVisitors {
                date: "2026-12-01".into(),
                visitors: 120,
                page_views: 340
            }
        );
        assert_eq!(
            rows[1],
            DailyVisitors {
                date: "2026-12-02".into(),
                visitors: 98,
                page_views: 210
            }
        );
    }

    #[test]
    fn empty_report_parses_to_no_rows() {
        assert!(parse_daily_visitors(&json!({})).is_empty());
        assert!(parse_page_visits(&json!({ "rows": [] })).is_empty());
        assert!(parse_referrers(&json!({})).is_empty());
    }

    #[test]
    fn parses_page_visits_and_referrers() {
        let pages = parse_page_visits(&json!({ "rows": [
            { "dimensionValues": [{ "value": "/pricing" }, { "value": "Pricing" }],
              "metricValues": [{ "value": "512" }] },
        ]}));
        assert_eq!(
            pages,
            vec![PageVisit {
                path: "/pricing".into(),
                title: "Pricing".into(),
                views: 512
            }]
        );

        let referrers = parse_referrers(&json!({ "rows": [
            { "dimensionValues": [{ "value": "google" }],
              "metricValues": [{ "value": "900" }] },
        ]}));
        assert_eq!(
            referrers,
            vec![Referrer {
                source: "google".into(),
                sessions: 900
            }]
        );
    }
}
