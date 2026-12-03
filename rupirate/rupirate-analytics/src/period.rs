//! A date range for an analytics query.

use chrono::{Duration, Utc};

/// A date range, in `YYYY-MM-DD` strings as the GA4 API expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyticsPeriod {
    pub start_date: String,
    pub end_date: String,
}

impl AnalyticsPeriod {
    pub fn new(start_date: impl Into<String>, end_date: impl Into<String>) -> Self {
        Self {
            start_date: start_date.into(),
            end_date: end_date.into(),
        }
    }

    /// The last `days` days, ending today.
    pub fn days(days: i64) -> Self {
        let today = Utc::now().date_naive();
        let start = today - Duration::days(days.max(1) - 1);
        Self {
            start_date: start.format("%Y-%m-%d").to_string(),
            end_date: today.format("%Y-%m-%d").to_string(),
        }
    }

    /// The last 7 days, ending today.
    pub fn week() -> Self {
        Self::days(7)
    }

    /// The last 30 days, ending today.
    pub fn month() -> Self {
        Self::days(30)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_builds_a_range_ending_today() {
        let period = AnalyticsPeriod::days(7);
        let today = Utc::now().date_naive().format("%Y-%m-%d").to_string();
        assert_eq!(period.end_date, today);
        assert_eq!(period.start_date.len(), 10);
        assert!(period.start_date < period.end_date);
    }
}
