//! Business opening-hours logic: is it open now, when does it open next.
//!
//! Build a weekly schedule with [`OpeningHours::builder`], one or more
//! time ranges per weekday, then ask [`OpeningHours::is_open_at`] or
//! [`OpeningHours::next_open_at`]. Times are naive local times — the
//! caller supplies the local `NaiveDateTime` for the business's timezone.
//! Ranges may cross midnight (e.g. `22:00-02:00`).
//!
//! ```rust
//! use chrono::{NaiveDate, NaiveTime};
//! use rupirate_opening_hours::OpeningHours;
//!
//! let hours = OpeningHours::builder()
//!     .monday("09:00-12:00").unwrap()
//!     .tuesday("09:00-17:00").unwrap()
//!     .build();
//!
//! let monday_10am = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
//!     .and_time(NaiveTime::from_hms_opt(10, 0, 0).unwrap());
//! assert!(hours.is_open_at(monday_10am));
//!
//! let monday_noon = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
//!     .and_time(NaiveTime::from_hms_opt(12, 30, 0).unwrap());
//! assert!(!hours.is_open_at(monday_noon));
//! ```

use chrono::{Datelike, Duration, NaiveDateTime, NaiveTime, Weekday};
use thiserror::Error;

/// Errors that can occur while building an opening-hours schedule.
#[derive(Debug, Error)]
pub enum OpeningHoursError {
    /// A time range string could not be parsed.
    #[error("invalid time range {0:?}: expected HH:MM-HH:MM")]
    InvalidRange(String),
    /// A time of day could not be parsed.
    #[error("invalid time {0:?}: expected HH:MM")]
    InvalidTime(String),
}

/// One open interval within a day, e.g. `09:00-17:00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeRange {
    start: NaiveTime,
    end: NaiveTime,
}

impl TimeRange {
    /// Parse a range like `"09:00-17:00"`. A range where `end <= start`
    /// is treated as crossing midnight (e.g. `22:00-02:00`).
    pub fn parse(s: &str) -> Result<Self, OpeningHoursError> {
        let (start_s, end_s) = s
            .split_once('-')
            .ok_or_else(|| OpeningHoursError::InvalidRange(s.to_string()))?;
        Ok(Self {
            start: parse_time(start_s.trim())
                .ok_or_else(|| OpeningHoursError::InvalidTime(start_s.trim().to_string()))?,
            end: parse_time(end_s.trim())
                .ok_or_else(|| OpeningHoursError::InvalidTime(end_s.trim().to_string()))?,
        })
    }

    /// Does this range cover `time` on its own day? For a range crossing
    /// midnight, this only answers for the part before midnight; the
    /// after-midnight part is handled by [`OpeningHours`] via the
    /// previous day.
    fn covers_same_day(&self, time: NaiveTime) -> bool {
        if self.end > self.start {
            time >= self.start && time < self.end
        } else {
            // Crosses midnight: covers start..24:00 on this day.
            time >= self.start
        }
    }

    /// Does this range cover `time` as the after-midnight part of a
    /// range that started the previous day?
    fn covers_after_midnight(&self, time: NaiveTime) -> bool {
        if self.end > self.start {
            false
        } else {
            time < self.end
        }
    }
}

fn parse_time(s: &str) -> Option<NaiveTime> {
    let (h, m) = s.split_once(':')?;
    let hour: u32 = h.parse().ok()?;
    let minute: u32 = m.parse().ok()?;
    NaiveTime::from_hms_opt(hour, minute, 0)
}

/// A weekly opening-hours schedule.
#[derive(Debug, Clone, Default)]
pub struct OpeningHours {
    /// Ranges per weekday, indexed by `Weekday::num_days_from_monday()`.
    days: [Vec<TimeRange>; 7],
}

impl OpeningHours {
    /// Start building a schedule.
    pub fn builder() -> OpeningHoursBuilder {
        OpeningHoursBuilder::default()
    }

    fn ranges_for(&self, day: Weekday) -> &[TimeRange] {
        &self.days[day.num_days_from_monday() as usize]
    }

    /// Is the business open at `at` (local naive time)?
    pub fn is_open_at(&self, at: NaiveDateTime) -> bool {
        let time = at.time();
        // Today's ranges (including the before-midnight part of overnight
        // ranges that start today).
        if self
            .ranges_for(at.weekday())
            .iter()
            .any(|r| r.covers_same_day(time))
        {
            return true;
        }
        // Yesterday's overnight ranges spilling past midnight.
        let yesterday = at.date() - Duration::days(1);
        self
            .ranges_for(yesterday.weekday())
            .iter()
            .any(|r| r.covers_after_midnight(time))
    }

    /// The next instant at which the business opens, at or after `from`.
    /// Searches up to 8 days ahead; returns `None` only if the schedule
    /// is entirely empty.
    pub fn next_open_at(&self, from: NaiveDateTime) -> Option<NaiveDateTime> {
        if self.is_open_at(from) {
            return Some(from);
        }
        for day_offset in 0..8 {
            let date = from.date() + Duration::days(day_offset);
            for range in self.ranges_for(date.weekday()) {
                let candidate = date.and_time(range.start);
                if candidate >= from {
                    return Some(candidate);
                }
                // An overnight range that started yesterday and is still
                // open was already handled by is_open_at; the next opening
                // after it is this range's start on its own day.
            }
        }
        None
    }

    /// The next instant at which the business closes, at or after `from`.
    /// Returns `None` if the business is closed at `from` and never opens
    /// in the next 8 days, or if it is open with no closing time in range.
    pub fn next_close_at(&self, from: NaiveDateTime) -> Option<NaiveDateTime> {
        // If currently open, find the end of the range we are in.
        if self.is_open_at(from) {
            let time = from.time();
            // A range from today.
            for range in self.ranges_for(from.weekday()) {
                if range.covers_same_day(time) {
                    let close_date = if range.end > range.start {
                        from.date()
                    } else {
                        from.date() + Duration::days(1)
                    };
                    return Some(close_date.and_time(range.end));
                }
            }
            // A range from yesterday spilling past midnight.
            let yesterday = from.date() - Duration::days(1);
            for range in self.ranges_for(yesterday.weekday()) {
                if range.covers_after_midnight(time) {
                    return Some(from.date().and_time(range.end));
                }
            }
        }
        // Closed now: find the next opening, then its close.
        let open = self.next_open_at(from)?;
        self.next_close_at(open)
    }

    /// The opening ranges for a weekday, as `(start, end)` pairs.
    pub fn ranges_for_day(&self, day: Weekday) -> Vec<(NaiveTime, NaiveTime)> {
        self.ranges_for(day)
            .iter()
            .map(|r| (r.start, r.end))
            .collect()
    }
}

/// Builder for [`OpeningHours`].
#[derive(Debug, Default)]
pub struct OpeningHoursBuilder {
    hours: OpeningHours,
}

impl OpeningHoursBuilder {
    /// Set one or more ranges for a weekday. Ranges are strings like
    /// `"09:00-17:00"`; pass several for split days (`"09:00-12:00"`,
    /// `"13:00-17:00"`).
    pub fn day(
        mut self,
        day: Weekday,
        ranges: &[&str],
    ) -> Result<Self, OpeningHoursError> {
        let mut parsed = Vec::with_capacity(ranges.len());
        for r in ranges {
            parsed.push(TimeRange::parse(r)?);
        }
        self.hours.days[day.num_days_from_monday() as usize] = parsed;
        Ok(self)
    }

    /// Ranges for Monday.
    pub fn monday(self, ranges: &str) -> Result<Self, OpeningHoursError> {
        self.day(Weekday::Mon, &[ranges])
    }

    /// Ranges for Tuesday.
    pub fn tuesday(self, ranges: &str) -> Result<Self, OpeningHoursError> {
        self.day(Weekday::Tue, &[ranges])
    }

    /// Ranges for Wednesday.
    pub fn wednesday(self, ranges: &str) -> Result<Self, OpeningHoursError> {
        self.day(Weekday::Wed, &[ranges])
    }

    /// Ranges for Thursday.
    pub fn thursday(self, ranges: &str) -> Result<Self, OpeningHoursError> {
        self.day(Weekday::Thu, &[ranges])
    }

    /// Ranges for Friday.
    pub fn friday(self, ranges: &str) -> Result<Self, OpeningHoursError> {
        self.day(Weekday::Fri, &[ranges])
    }

    /// Ranges for Saturday.
    pub fn saturday(self, ranges: &str) -> Result<Self, OpeningHoursError> {
        self.day(Weekday::Sat, &[ranges])
    }

    /// Ranges for Sunday.
    pub fn sunday(self, ranges: &str) -> Result<Self, OpeningHoursError> {
        self.day(Weekday::Sun, &[ranges])
    }

    /// Finish building.
    pub fn build(self) -> OpeningHours {
        self.hours
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use chrono::NaiveDate;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_time(NaiveTime::from_hms_opt(h, min, 0).unwrap())
    }

    fn weekday_hours() -> OpeningHours {
        // 2026-12-07 is a Monday.
        OpeningHours::builder()
            .monday("09:00-12:00")
            .unwrap()
            .tuesday("09:00-17:00")
            .unwrap()
            .build()
    }

    #[test]
    fn open_during_hours_closed_outside() {
        let h = weekday_hours();
        assert!(h.is_open_at(at(2026, 12, 7, 10, 0)));
        assert!(!h.is_open_at(at(2026, 12, 7, 8, 59)));
        assert!(!h.is_open_at(at(2026, 12, 7, 12, 0))); // end is exclusive
        assert!(h.is_open_at(at(2026, 12, 8, 16, 59)));
        assert!(!h.is_open_at(at(2026, 12, 9, 10, 0))); // Wednesday: no hours
    }

    #[test]
    fn split_day_with_two_ranges() {
        let h = OpeningHours::builder()
            .day(Weekday::Mon, &["09:00-12:00", "13:00-17:00"])
            .unwrap()
            .build();
        assert!(h.is_open_at(at(2026, 12, 7, 11, 0)));
        assert!(!h.is_open_at(at(2026, 12, 7, 12, 30)));
        assert!(h.is_open_at(at(2026, 12, 7, 14, 0)));
    }

    #[test]
    fn overnight_range_spills_past_midnight() {
        let h = OpeningHours::builder()
            .day(Weekday::Fri, &["22:00-02:00"])
            .unwrap()
            .build();
        // 2026-12-11 is a Friday.
        assert!(h.is_open_at(at(2026, 12, 11, 23, 0)));
        assert!(h.is_open_at(at(2026, 12, 12, 1, 0))); // Saturday 01:00
        assert!(!h.is_open_at(at(2026, 12, 12, 3, 0)));
        assert!(!h.is_open_at(at(2026, 12, 11, 21, 0)));
    }

    #[test]
    fn next_open_at_finds_later_today_and_next_days() {
        let h = weekday_hours();
        assert_eq!(
            h.next_open_at(at(2026, 12, 7, 7, 0)),
            Some(at(2026, 12, 7, 9, 0))
        );
        // Monday 13:00 is after Monday's only range; next is Tuesday 09:00.
        assert_eq!(
            h.next_open_at(at(2026, 12, 7, 13, 0)),
            Some(at(2026, 12, 8, 9, 0))
        );
        // Already open: returns the query time itself.
        assert_eq!(
            h.next_open_at(at(2026, 12, 7, 10, 0)),
            Some(at(2026, 12, 7, 10, 0))
        );
    }

    #[test]
    fn next_close_at_finds_closing_time() {
        let h = weekday_hours();
        assert_eq!(
            h.next_close_at(at(2026, 12, 7, 10, 0)),
            Some(at(2026, 12, 7, 12, 0))
        );
        // Closed now: next close is after the next opening.
        assert_eq!(
            h.next_close_at(at(2026, 12, 7, 13, 0)),
            Some(at(2026, 12, 8, 17, 0))
        );
    }

    #[test]
    fn overnight_close_is_the_next_day() {
        let h = OpeningHours::builder()
            .day(Weekday::Fri, &["22:00-02:00"])
            .unwrap()
            .build();
        assert_eq!(
            h.next_close_at(at(2026, 12, 11, 23, 30)),
            Some(at(2026, 12, 12, 2, 0))
        );
    }

    #[test]
    fn empty_schedule_is_never_open() {
        let h = OpeningHours::builder().build();
        assert!(!h.is_open_at(at(2026, 12, 7, 10, 0)));
        assert_eq!(h.next_open_at(at(2026, 12, 7, 10, 0)), None);
    }

    #[test]
    fn invalid_range_is_an_error() {
        assert!(matches!(
            TimeRange::parse("notarange"),
            Err(OpeningHoursError::InvalidRange(_))
        ));
        assert!(matches!(
            TimeRange::parse("25:00-26:00"),
            Err(OpeningHoursError::InvalidTime(_))
        ));
    }

    proptest! {
        #[test]
        fn fuzz_time_range_parse_never_panics(s in ".*") {
            // Any string must parse or fail cleanly — never panic.
            let _ = TimeRange::parse(&s);
        }
    }

}
