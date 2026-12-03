//! Analytics — Google Analytics 4 reporting.
//!
//! An `Analytics` service in the shape of Spatie Analytics: visitors and
//! page views per day, most visited pages, and top referrers, fetched
//! from the GA4 Data API.

pub mod analytics;
pub mod config;
pub mod period;
pub mod provider;

pub use analytics::{Analytics, DailyVisitors, PageVisit, Referrer};
pub use config::AnalyticsConfig;
pub use period::AnalyticsPeriod;
pub use provider::AnalyticsServiceProvider;
