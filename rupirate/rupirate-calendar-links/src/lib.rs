//! Generate Google, Outlook and Yahoo calendar links from an event, plus
//! an ICS file body — the Rust equivalent of Spatie's Calendar Links
//! package.
//!
//! ```rust
//! use chrono::{TimeZone, Utc};
//! use rupirate_calendar_links::Event;
//!
//! let event = Event::new("Team lunch")
//!     .start(Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap())
//!     .end(Utc.with_ymd_and_hms(2026, 12, 10, 13, 0, 0).unwrap())
//!     .description("Weekly team lunch")
//!     .location("Main office");
//!
//! let google = event.google().unwrap();
//! assert!(google.starts_with("https://calendar.google.com/calendar/render?action=TEMPLATE"));
//! ```

use chrono::{DateTime, Utc};
use thiserror::Error;

/// Errors that can occur while building a calendar link.
#[derive(Debug, Error)]
pub enum CalendarLinksError {
    /// The event has no start date set.
    #[error("event has no start date")]
    MissingStart,
    /// The event has no end date set.
    #[error("event has no end date")]
    MissingEnd,
    /// The end date is before the start date.
    #[error("event end ({end}) is before start ({start})")]
    EndBeforeStart {
        /// The start date.
        start: DateTime<Utc>,
        /// The end date.
        end: DateTime<Utc>,
    },
}

/// A calendar event. Build it with the fluent setters; `title` is required.
#[derive(Debug, Clone)]
pub struct Event {
    title: String,
    start: Option<DateTime<Utc>>,
    end: Option<DateTime<Utc>>,
    description: Option<String>,
    location: Option<String>,
    all_day: bool,
}

impl Event {
    /// Create an event with the given title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            start: None,
            end: None,
            description: None,
            location: None,
            all_day: false,
        }
    }

    /// Event start (UTC).
    pub fn start(mut self, start: DateTime<Utc>) -> Self {
        self.start = Some(start);
        self
    }

    /// Event end (UTC).
    pub fn end(mut self, end: DateTime<Utc>) -> Self {
        self.end = Some(end);
        self
    }

    /// Optional description shown in the calendar entry.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Optional location shown in the calendar entry.
    pub fn location(mut self, location: impl Into<String>) -> Self {
        self.location = Some(location.into());
        self
    }

    /// Mark the event as all-day. The end date is then treated as an
    /// exclusive end day (the day after the last day), matching the
    /// Google/Outlook convention.
    pub fn all_day(mut self, all_day: bool) -> Self {
        self.all_day = all_day;
        self
    }

    fn validate(&self) -> Result<(DateTime<Utc>, DateTime<Utc>), CalendarLinksError> {
        let start = self.start.ok_or(CalendarLinksError::MissingStart)?;
        let end = self.end.ok_or(CalendarLinksError::MissingEnd)?;
        if end < start {
            return Err(CalendarLinksError::EndBeforeStart { start, end });
        }
        Ok((start, end))
    }

    /// A "Add to Google Calendar" link.
    pub fn google(&self) -> Result<String, CalendarLinksError> {
        let (start, end) = self.validate()?;
        let (start_s, end_s) = if self.all_day {
            (
                start.format("%Y%m%d").to_string(),
                end.format("%Y%m%d").to_string(),
            )
        } else {
            (
                start.format("%Y%m%dT%H%M%SZ").to_string(),
                end.format("%Y%m%dT%H%M%SZ").to_string(),
            )
        };
        let mut url = format!(
            "https://calendar.google.com/calendar/render?action=TEMPLATE&text={}&dates={}%2F{}",
            urlencoding::encode(&self.title),
            start_s,
            end_s
        );
        if let Some(details) = &self.description {
            url.push_str(&format!("&details={}", urlencoding::encode(details)));
        }
        if let Some(location) = &self.location {
            url.push_str(&format!("&location={}", urlencoding::encode(location)));
        }
        Ok(url)
    }

    /// An "Add to Outlook.com calendar" link.
    pub fn outlook(&self) -> Result<String, CalendarLinksError> {
        let (start, end) = self.validate()?;
        let fmt = |dt: DateTime<Utc>| dt.format("%Y-%m-%dT%H:%M:%S.000Z").to_string();
        let mut url = format!(
            "https://outlook.live.com/calendar/0/deeplink/compose?subject={}&startdt={}&enddt={}&path=%2Fcalendar%2Faction%2Fcompose&rru=addevent",
            urlencoding::encode(&self.title),
            urlencoding::encode(&fmt(start)),
            urlencoding::encode(&fmt(end)),
        );
        if let Some(details) = &self.description {
            url.push_str(&format!("&body={}", urlencoding::encode(details)));
        }
        if let Some(location) = &self.location {
            url.push_str(&format!("&location={}", urlencoding::encode(location)));
        }
        Ok(url)
    }

    /// An "Add to Yahoo Calendar" link.
    pub fn yahoo(&self) -> Result<String, CalendarLinksError> {
        let (start, end) = self.validate()?;
        let fmt = |dt: DateTime<Utc>| dt.format("%Y%m%dT%H%M%SZ").to_string();
        let mut url = format!(
            "https://calendar.yahoo.com/?v=60&view=d&type=20&title={}&st={}&et={}",
            urlencoding::encode(&self.title),
            fmt(start),
            fmt(end),
        );
        if let Some(details) = &self.description {
            url.push_str(&format!("&desc={}", urlencoding::encode(details)));
        }
        if let Some(location) = &self.location {
            url.push_str(&format!("&in_loc={}", urlencoding::encode(location)));
        }
        Ok(url)
    }

    /// The event as an ICS (iCalendar) file body, suitable for a `.ics`
    /// download link or attachment.
    pub fn ics(&self) -> Result<String, CalendarLinksError> {
        let (start, end) = self.validate()?;
        let (start_s, end_s, date_only) = if self.all_day {
            (
                start.format("%Y%m%d").to_string(),
                end.format("%Y%m%d").to_string(),
                true,
            )
        } else {
            (
                start.format("%Y%m%dT%H%M%SZ").to_string(),
                end.format("%Y%m%dT%H%M%SZ").to_string(),
                false,
            )
        };
        let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
        let uid = format!(
            "{}@rupirate-calendar-links",
            start.format("%Y%m%dT%H%M%S")
        );
        let dtstart = if date_only {
            format!("DTSTART;VALUE=DATE:{start_s}")
        } else {
            format!("DTSTART:{start_s}")
        };
        let dtend = if date_only {
            format!("DTEND;VALUE=DATE:{end_s}")
        } else {
            format!("DTEND:{end_s}")
        };
        let mut lines = vec![
            "BEGIN:VCALENDAR".to_string(),
            "VERSION:2.0".to_string(),
            "PRODID:-//rupirate//Calendar Links//EN".to_string(),
            "BEGIN:VEVENT".to_string(),
            format!("UID:{uid}"),
            format!("DTSTAMP:{stamp}"),
            dtstart,
            dtend,
            format!("SUMMARY:{}", escape_ics(&self.title)),
        ];
        if let Some(details) = &self.description {
            lines.push(format!("DESCRIPTION:{}", escape_ics(details)));
        }
        if let Some(location) = &self.location {
            lines.push(format!("LOCATION:{}", escape_ics(location)));
        }
        lines.push("END:VEVENT".to_string());
        lines.push("END:VCALENDAR".to_string());
        Ok(lines.join("\r\n") + "\r\n")
    }
}

fn escape_ics(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn event() -> Event {
        Event::new("Team lunch")
            .start(Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap())
            .end(Utc.with_ymd_and_hms(2026, 12, 10, 13, 0, 0).unwrap())
            .description("Weekly team lunch")
            .location("Main office")
    }

    #[test]
    fn google_link_contains_title_and_dates() {
        let url = event().google().unwrap();
        assert!(url.starts_with(
            "https://calendar.google.com/calendar/render?action=TEMPLATE"
        ));
        assert!(url.contains("text=Team%20lunch"));
        assert!(url.contains("dates=20261210T120000Z%2F20261210T130000Z"));
        assert!(url.contains("details=Weekly%20team%20lunch"));
        assert!(url.contains("location=Main%20office"));
    }

    #[test]
    fn outlook_link_contains_iso_dates() {
        let url = event().outlook().unwrap();
        assert!(url.starts_with("https://outlook.live.com/calendar/0/deeplink/compose"));
        assert!(url.contains("startdt=2026-12-10T12%3A00%3A00.000Z"));
        assert!(url.contains("enddt=2026-12-10T13%3A00%3A00.000Z"));
    }

    #[test]
    fn yahoo_link_contains_dates() {
        let url = event().yahoo().unwrap();
        assert!(url.starts_with("https://calendar.yahoo.com/"));
        assert!(url.contains("st=20261210T120000Z"));
        assert!(url.contains("et=20261210T130000Z"));
    }

    #[test]
    fn all_day_uses_date_only_format() {
        let url = Event::new("Holiday")
            .start(Utc.with_ymd_and_hms(2026, 12, 25, 0, 0, 0).unwrap())
            .end(Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap())
            .all_day(true)
            .google()
            .unwrap();
        assert!(url.contains("dates=20261225%2F20261226"));
        assert!(!url.contains("20261225T"));
    }

    #[test]
    fn ics_body_is_well_formed() {
        let ics = event().ics().unwrap();
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\n"));
        assert!(ics.contains("SUMMARY:Team lunch\r\n"));
        assert!(ics.contains("DTSTART:20261210T120000Z\r\n"));
        assert!(ics.contains("DTEND:20261210T130000Z\r\n"));
        assert!(ics.contains("DESCRIPTION:Weekly team lunch\r\n"));
        assert!(ics.contains("LOCATION:Main office\r\n"));
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
    }

    #[test]
    fn ics_all_day_uses_value_date() {
        let ics = Event::new("Holiday")
            .start(Utc.with_ymd_and_hms(2026, 12, 25, 0, 0, 0).unwrap())
            .end(Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap())
            .all_day(true)
            .ics()
            .unwrap();
        assert!(ics.contains("DTSTART;VALUE=DATE:20261225\r\n"));
        assert!(ics.contains("DTEND;VALUE=DATE:20261226\r\n"));
    }

    #[test]
    fn missing_dates_are_errors() {
        assert!(matches!(
            Event::new("x").google().unwrap_err(),
            CalendarLinksError::MissingStart
        ));
        assert!(matches!(
            Event::new("x")
                .start(Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap())
                .google()
                .unwrap_err(),
            CalendarLinksError::MissingEnd
        ));
    }

    #[test]
    fn end_before_start_is_an_error() {
        let err = Event::new("x")
            .start(Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).unwrap())
            .end(Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap())
            .google()
            .unwrap_err();
        assert!(matches!(err, CalendarLinksError::EndBeforeStart { .. }));
    }
}
