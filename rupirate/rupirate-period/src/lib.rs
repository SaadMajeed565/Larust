//! Date periods and intervals: overlap, contains, boundaries.
//!
//! A [`Period`] is a half-open interval `[start, end)` over
//! [`chrono::DateTime<Utc>`] — the end instant itself is not part of the
//! period, which makes back-to-back periods (one ending exactly when the
//! next starts) not overlap, matching the usual calendar convention.
//!
//! ```rust
//! use chrono::{TimeZone, Utc};
//! use rupirate_period::Period;
//!
//! let jan = Period::new(
//!     Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
//!     Utc.with_ymd_and_hms(2026, 2, 1, 0, 0, 0).unwrap(),
//! ).unwrap();
//! let mid_jan = Period::new(
//!     Utc.with_ymd_and_hms(2026, 1, 15, 0, 0, 0).unwrap(),
//!     Utc.with_ymd_and_hms(2026, 1, 20, 0, 0, 0).unwrap(),
//! ).unwrap();
//! assert!(jan.contains_period(&mid_jan));
//! assert!(jan.overlaps(&mid_jan));
//! ```

use chrono::{DateTime, Duration, Utc};
use thiserror::Error;

/// Errors that can occur when constructing a period.
#[derive(Debug, Error)]
pub enum PeriodError {
    /// The end instant is before the start instant.
    #[error("period end ({end}) is before start ({start})")]
    EndBeforeStart {
        /// The start instant.
        start: DateTime<Utc>,
        /// The end instant.
        end: DateTime<Utc>,
    },
}

/// A half-open date/time interval `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Period {
    start: DateTime<Utc>,
    end: DateTime<Utc>,
}

impl Period {
    /// Create a period from `start` (inclusive) to `end` (exclusive).
    /// Returns an error if `end` is before `start`; an empty period
    /// (`start == end`) is allowed.
    pub fn new(start: DateTime<Utc>, end: DateTime<Utc>) -> Result<Self, PeriodError> {
        if end < start {
            return Err(PeriodError::EndBeforeStart { start, end });
        }
        Ok(Self { start, end })
    }

    /// Create a period without validation (for trusted inputs only).
    ///
    /// When `end < start`, relational methods (`contains`, `overlaps`,
    /// `intersect`, …) return conservative results (`false` / `None`) rather
    /// than applying half-open interval logic to an invalid range. Prefer
    /// [`Period::new`] for any data that is not already validated.
    pub fn new_unchecked(start: DateTime<Utc>, end: DateTime<Utc>) -> Self {
        Self { start, end }
    }

    /// `true` when `end >= start` (the invariant enforced by [`Period::new`]).
    pub fn is_valid(&self) -> bool {
        self.end >= self.start
    }

    /// Create a period starting at `start` lasting `duration`.
    ///
    /// Returns an error when `duration` is negative (that would put `end`
    /// before `start`) or when adding `duration` overflows the timeline.
    pub fn starting_at(
        start: DateTime<Utc>,
        duration: Duration,
    ) -> Result<Self, PeriodError> {
        let end = start
            .checked_add_signed(duration)
            .ok_or(PeriodError::EndBeforeStart {
                start,
                // Overflow has no representable end; surface the same
                // invariant callers already handle for invalid ranges.
                end: start,
            })?;
        Self::new(start, end)
    }

    /// The inclusive start instant.
    pub fn start(&self) -> DateTime<Utc> {
        self.start
    }

    /// The exclusive end instant.
    pub fn end(&self) -> DateTime<Utc> {
        self.end
    }

    /// Length of the period.
    pub fn duration(&self) -> Duration {
        self.end - self.start
    }

    /// `true` when the period has zero length.
    pub fn is_empty(&self) -> bool {
        self.start == self.end
    }

    /// Does the period contain the instant `at`?
    pub fn contains(&self, at: DateTime<Utc>) -> bool {
        self.is_valid() && at >= self.start && at < self.end
    }

    /// Does this period fully contain `other`?
    pub fn contains_period(&self, other: &Period) -> bool {
        self.is_valid()
            && other.is_valid()
            && self.start <= other.start
            && self.end >= other.end
    }

    /// Do the two periods share any instant? Back-to-back periods
    /// (one ending exactly when the other starts) do not overlap.
    pub fn overlaps(&self, other: &Period) -> bool {
        if !self.is_valid() || !other.is_valid() {
            return false;
        }
        self.start < other.end && other.start < self.end
    }

    /// Do the two periods touch or overlap (no gap between them)?
    pub fn touches_or_overlaps(&self, other: &Period) -> bool {
        if !self.is_valid() || !other.is_valid() {
            return false;
        }
        self.start <= other.end && other.start <= self.end
    }

    /// The intersection of the two periods, or `None` if they do not
    /// overlap.
    pub fn intersect(&self, other: &Period) -> Option<Period> {
        if !self.overlaps(other) {
            return None;
        }
        let start = self.start.max(other.start);
        let end = self.end.min(other.end);
        Period::new(start, end).ok()
    }

    /// The smallest period covering both, or `None` if there is a gap
    /// between them.
    pub fn union(&self, other: &Period) -> Option<Period> {
        if !self.touches_or_overlaps(other) {
            return None;
        }
        let start = self.start.min(other.start);
        let end = self.end.max(other.end);
        Period::new(start, end).ok()
    }

    /// The gap between the two periods, or `None` if they overlap or
    /// touch. The gap runs from the end of the earlier period to the
    /// start of the later one.
    pub fn gap(&self, other: &Period) -> Option<Period> {
        if !self.is_valid() || !other.is_valid() || self.touches_or_overlaps(other) {
            return None;
        }
        if self.end <= other.start {
            Period::new(self.end, other.start).ok()
        } else {
            Period::new(other.end, self.start).ok()
        }
    }

    /// A new period with the same start but a different end.
    pub fn with_end(&self, end: DateTime<Utc>) -> Result<Period, PeriodError> {
        Period::new(self.start, end)
    }

    /// A new period with the same end but a different start.
    pub fn with_start(&self, start: DateTime<Utc>) -> Result<Period, PeriodError> {
        Period::new(start, self.end)
    }
}

impl std::fmt::Display for Period {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}..{}", self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn dt(y: i32, m: u32, d: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap()
    }

    fn jan() -> Period {
        Period::new(dt(2026, 1, 1), dt(2026, 2, 1)).unwrap()
    }

    fn mid_jan() -> Period {
        Period::new(dt(2026, 1, 15), dt(2026, 1, 20)).unwrap()
    }

    fn feb() -> Period {
        Period::new(dt(2026, 2, 1), dt(2026, 3, 1)).unwrap()
    }

    #[test]
    fn contains_is_half_open() {
        let p = jan();
        assert!(p.contains(dt(2026, 1, 1)));
        assert!(p.contains(dt(2026, 1, 31)));
        assert!(!p.contains(dt(2026, 2, 1)));
        assert!(!p.contains(dt(2025, 12, 31)));
    }

    #[test]
    fn overlap_and_containment() {
        assert!(jan().overlaps(&mid_jan()));
        assert!(jan().contains_period(&mid_jan()));
        assert!(!mid_jan().contains_period(&jan()));
    }

    #[test]
    fn back_to_back_periods_do_not_overlap() {
        assert!(!jan().overlaps(&feb()));
        assert!(jan().touches_or_overlaps(&feb()));
        assert!(jan().intersect(&feb()).is_none());
    }

    #[test]
    fn intersect_and_union() {
        let inter = jan().intersect(&mid_jan()).unwrap();
        assert_eq!(inter, mid_jan());
        let union = jan().union(&feb()).unwrap();
        assert_eq!(union.start(), dt(2026, 1, 1));
        assert_eq!(union.end(), dt(2026, 3, 1));
    }

    #[test]
    fn gap_between_disjoint_periods() {
        let march = Period::new(dt(2026, 3, 1), dt(2026, 4, 1)).unwrap();
        let gap = jan().gap(&march).unwrap();
        assert_eq!(gap.start(), dt(2026, 2, 1));
        assert_eq!(gap.end(), dt(2026, 3, 1));
        assert!(jan().union(&march).is_none());
        assert!(jan().gap(&feb()).is_none());
    }

    #[test]
    fn end_before_start_is_an_error() {
        assert!(matches!(
            Period::new(dt(2026, 2, 1), dt(2026, 1, 1)),
            Err(PeriodError::EndBeforeStart { .. })
        ));
    }

    #[test]
    fn empty_period_is_allowed_and_contains_nothing() {
        let p = Period::new(dt(2026, 1, 1), dt(2026, 1, 1)).unwrap();
        assert!(p.is_empty());
        assert!(!p.contains(dt(2026, 1, 1)));
        assert_eq!(p.duration(), Duration::zero());
    }

    #[test]
    fn duration_and_starting_at() {
        let p = Period::starting_at(dt(2026, 1, 1), Duration::days(10)).unwrap();
        assert_eq!(p.duration(), Duration::days(10));
        assert_eq!(p.end(), dt(2026, 1, 11));
    }

    #[test]
    fn starting_at_rejects_negative_duration() {
        let err = Period::starting_at(dt(2026, 1, 10), Duration::days(-3)).unwrap_err();
        assert!(matches!(err, PeriodError::EndBeforeStart { .. }));
    }

    #[test]
    fn invalid_unchecked_is_marked_and_conservative() {
        let inverted = Period::new_unchecked(dt(2026, 3, 1), dt(2026, 2, 1));
        assert!(!inverted.is_valid());
        assert!(!inverted.contains(dt(2026, 2, 15)));
        assert!(!jan().overlaps(&inverted));
        assert!(!jan().contains_period(&inverted));
        assert!(jan().intersect(&inverted).is_none());
        assert!(inverted.intersect(&jan()).is_none());
    }

    #[test]
    fn wide_invalid_unchecked_does_not_overlap_or_intersect_spoof() {
        // Inverted span that would overlap valid jan under broken comparisons.
        let spoof = Period::new_unchecked(dt(2026, 4, 1), dt(2026, 1, 1));
        assert!(!spoof.is_valid());
        assert!(!jan().overlaps(&spoof));
        assert!(jan().intersect(&spoof).is_none());
        assert!(spoof.union(&jan()).is_none());
    }

    #[test]
    fn starting_at_rejects_duration_overflow() {
        let err = Period::starting_at(dt(2026, 1, 1), Duration::max_value()).unwrap_err();
        assert!(matches!(err, PeriodError::EndBeforeStart { .. }));
    }

    #[test]
    fn empty_period_is_not_open_access() {
        let empty = Period::new(dt(2026, 1, 15), dt(2026, 1, 15)).unwrap();
        assert!(empty.is_empty());
        assert!(!empty.contains(dt(2026, 1, 15)));
        assert!(!empty.overlaps(&mid_jan()));
    }
}
