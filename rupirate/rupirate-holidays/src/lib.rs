//! Holiday calendars: country and year to holiday dates.
//!
//! [`Holidays::for_country`] returns the public holidays for a supported
//! country code and year. Fixed-date holidays come from a built-in table;
//! moveable feasts (Easter and its dependents) are computed with the
//! Gregorian Easter algorithm, so no external data or network is needed.
//!
//! Supported countries: `US`, `GB` (England & Wales), `DE`, `FR`, `NL`,
//! `CA`, `AU`, `JP`. Unknown codes return an empty list — check
//! [`supported_countries`] for the full set.
//!
//! ```rust
//! use rupirate_holidays::Holidays;
//!
//! let us_2026 = Holidays::for_country("US", 2026);
//! assert!(us_2026.iter().any(|h| h.name == "Christmas Day"));
//!
//! let christmas = us_2026.iter().find(|h| h.name == "Christmas Day").unwrap();
//! assert_eq!(christmas.date.to_string(), "2026-12-25");
//! ```

use chrono::{Datelike, NaiveDate};
use thiserror::Error;

/// Errors that can occur while working with holiday calendars.
#[derive(Debug, Error)]
pub enum HolidaysError {
    /// The year is out of the supported range (1..=9999).
    #[error("unsupported year: {0}")]
    UnsupportedYear(i32),
}

/// A single holiday.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Holiday {
    /// The holiday's name.
    pub name: String,
    /// The date it falls on.
    pub date: NaiveDate,
}

impl Holiday {
    fn new(name: &str, date: NaiveDate) -> Self {
        Self {
            name: name.to_string(),
            date,
        }
    }
}

/// Country codes with a built-in holiday table.
pub fn supported_countries() -> &'static [&'static str] {
    &["US", "GB", "DE", "FR", "NL", "CA", "AU", "JP"]
}

/// Holiday calendars.
pub struct Holidays;

impl Holidays {
    /// All holidays for `country` (ISO 3166-1 alpha-2, case-insensitive)
    /// in `year`, sorted by date. Returns an empty list for unknown
    /// country codes.
    pub fn for_country(country: &str, year: i32) -> Vec<Holiday> {
        let mut holidays = match country.to_ascii_uppercase().as_str() {
            "US" => us(year),
            "GB" => gb(year),
            "DE" => de(year),
            "FR" => fr(year),
            "NL" => nl(year),
            "CA" => ca(year),
            "AU" => au(year),
            "JP" => jp(year),
            _ => Vec::new(),
        };
        holidays.sort_by_key(|h| h.date);
        holidays
    }

    /// Is `date` a holiday in `country`?
    pub fn is_holiday(country: &str, date: NaiveDate) -> bool {
        Self::for_country(country, date.year())
            .iter()
            .any(|h| h.date == date)
    }

    /// The holiday falling on `date` in `country`, if any.
    pub fn on(country: &str, date: NaiveDate) -> Option<Holiday> {
        Self::for_country(country, date.year())
            .into_iter()
            .find(|h| h.date == date)
    }
}

/// Easter Sunday for a Gregorian year (Anonymous Gregorian algorithm).
pub fn easter_sunday(year: i32) -> NaiveDate {
    let a = year % 19;
    let b = year / 100;
    let c = year % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = ((h + l - 7 * m + 114) % 31) + 1;
    NaiveDate::from_ymd_opt(year, month as u32, day as u32)
        .expect("Easter algorithm always yields a valid date")
}

fn fixed(year: i32, month: u32, day: u32, name: &str) -> Holiday {
    Holiday::new(
        name,
        NaiveDate::from_ymd_opt(year, month, day).expect("fixed holiday date is valid"),
    )
}

/// Shift a holiday that falls on a weekend to the nearest weekday
/// (Saturday -> Friday, Sunday -> Monday), as the US federal calendar does.
fn observed_us(date: NaiveDate, name: &str) -> Holiday {
    let shifted = match date.weekday() {
        chrono::Weekday::Sat => date - chrono::Duration::days(1),
        chrono::Weekday::Sun => date + chrono::Duration::days(1),
        _ => date,
    };
    Holiday::new(name, shifted)
}

/// Nth weekday of a month (e.g. 3rd Monday of January).
fn nth_weekday(year: i32, month: u32, weekday: chrono::Weekday, n: u32) -> NaiveDate {
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap();
    let offset = (weekday.num_days_from_monday() + 7 - first.weekday().num_days_from_monday()) % 7;
    first + chrono::Duration::days((offset + (n - 1) * 7) as i64)
}

/// Last weekday of a month (e.g. last Monday of May).
fn last_weekday(year: i32, month: u32, weekday: chrono::Weekday) -> NaiveDate {
    let (ny, nm) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let mut d = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap() - chrono::Duration::days(1);
    while d.weekday() != weekday {
        d -= chrono::Duration::days(1);
    }
    d
}

fn us(year: i32) -> Vec<Holiday> {
    use chrono::Weekday::*;
    let easter = easter_sunday(year);
    vec![
        observed_us(fixed(year, 1, 1, "New Year's Day").date, "New Year's Day"),
        Holiday::new("Martin Luther King Jr. Day", nth_weekday(year, 1, Mon, 3)),
        Holiday::new("Presidents' Day", nth_weekday(year, 2, Mon, 3)),
        Holiday::new("Memorial Day", last_weekday(year, 5, Mon)),
        observed_us(fixed(year, 6, 19, "Juneteenth").date, "Juneteenth"),
        observed_us(
            fixed(year, 7, 4, "Independence Day").date,
            "Independence Day",
        ),
        Holiday::new("Labor Day", nth_weekday(year, 9, Mon, 1)),
        Holiday::new("Columbus Day", nth_weekday(year, 10, Mon, 2)),
        observed_us(fixed(year, 11, 11, "Veterans Day").date, "Veterans Day"),
        Holiday::new("Thanksgiving Day", nth_weekday(year, 11, Thu, 4)),
        observed_us(fixed(year, 12, 25, "Christmas Day").date, "Christmas Day"),
        // Good Friday is not a federal holiday but is widely observed.
        Holiday::new("Good Friday", easter - chrono::Duration::days(2)),
    ]
}

fn gb(year: i32) -> Vec<Holiday> {
    use chrono::Weekday::*;
    let easter = easter_sunday(year);
    let mut h = vec![
        fixed(year, 1, 1, "New Year's Day"),
        Holiday::new("Good Friday", easter - chrono::Duration::days(2)),
        Holiday::new("Easter Monday", easter + chrono::Duration::days(1)),
        Holiday::new("Early May bank holiday", nth_weekday(year, 5, Mon, 1)),
        Holiday::new("Spring bank holiday", last_weekday(year, 5, Mon)),
        Holiday::new("Summer bank holiday", last_weekday(year, 8, Mon)),
        fixed(year, 12, 25, "Christmas Day"),
        fixed(year, 12, 26, "Boxing Day"),
    ];
    // Substitute days: a bank holiday falling on a weekend moves to Monday.
    for holiday in h.iter_mut() {
        if holiday.date.weekday() == Sat {
            holiday.date += chrono::Duration::days(2);
        } else if holiday.date.weekday() == Sun {
            holiday.date += chrono::Duration::days(1);
        }
    }
    h
}

fn de(year: i32) -> Vec<Holiday> {
    let easter = easter_sunday(year);
    vec![
        fixed(year, 1, 1, "New Year's Day"),
        Holiday::new("Good Friday", easter - chrono::Duration::days(2)),
        Holiday::new("Easter Monday", easter + chrono::Duration::days(1)),
        fixed(year, 5, 1, "Labour Day"),
        Holiday::new(
            "German Unity Day",
            fixed(year, 10, 3, "German Unity Day").date,
        ),
        fixed(year, 12, 25, "Christmas Day"),
        fixed(year, 12, 26, "Second Christmas Day"),
    ]
}

fn fr(year: i32) -> Vec<Holiday> {
    let easter = easter_sunday(year);
    vec![
        fixed(year, 1, 1, "New Year's Day"),
        Holiday::new("Easter Monday", easter + chrono::Duration::days(1)),
        fixed(year, 5, 1, "Labour Day"),
        fixed(year, 5, 8, "Victory Day"),
        Holiday::new("Ascension Day", easter + chrono::Duration::days(39)),
        Holiday::new("Whit Monday", easter + chrono::Duration::days(50)),
        fixed(year, 7, 14, "Bastille Day"),
        fixed(year, 8, 15, "Assumption Day"),
        fixed(year, 11, 1, "All Saints' Day"),
        fixed(year, 11, 11, "Armistice Day"),
        fixed(year, 12, 25, "Christmas Day"),
    ]
}

fn nl(year: i32) -> Vec<Holiday> {
    let easter = easter_sunday(year);
    vec![
        fixed(year, 1, 1, "New Year's Day"),
        Holiday::new("Good Friday", easter - chrono::Duration::days(2)),
        Holiday::new("Easter Sunday", easter),
        Holiday::new("Easter Monday", easter + chrono::Duration::days(1)),
        fixed(year, 4, 27, "King's Day"),
        Holiday::new("Ascension Day", easter + chrono::Duration::days(39)),
        Holiday::new("Whit Sunday", easter + chrono::Duration::days(49)),
        Holiday::new("Whit Monday", easter + chrono::Duration::days(50)),
        fixed(year, 12, 25, "Christmas Day"),
        fixed(year, 12, 26, "Boxing Day"),
    ]
}

fn ca(year: i32) -> Vec<Holiday> {
    use chrono::Weekday::*;
    let easter = easter_sunday(year);
    vec![
        fixed(year, 1, 1, "New Year's Day"),
        Holiday::new("Good Friday", easter - chrono::Duration::days(2)),
        Holiday::new(
            "Victoria Day",
            nth_weekday(year, 5, Mon, 3) - chrono::Duration::days(7),
        ),
        fixed(year, 7, 1, "Canada Day"),
        Holiday::new("Labour Day", nth_weekday(year, 9, Mon, 1)),
        Holiday::new("Thanksgiving Day", nth_weekday(year, 10, Mon, 2)),
        fixed(year, 11, 11, "Remembrance Day"),
        fixed(year, 12, 25, "Christmas Day"),
        fixed(year, 12, 26, "Boxing Day"),
    ]
}

fn au(year: i32) -> Vec<Holiday> {
    use chrono::Weekday::*;
    let easter = easter_sunday(year);
    vec![
        fixed(year, 1, 1, "New Year's Day"),
        fixed(year, 1, 26, "Australia Day"),
        Holiday::new("Good Friday", easter - chrono::Duration::days(2)),
        Holiday::new("Easter Saturday", easter - chrono::Duration::days(1)),
        Holiday::new("Easter Monday", easter + chrono::Duration::days(1)),
        fixed(year, 4, 25, "ANZAC Day"),
        Holiday::new("Queen's Birthday", nth_weekday(year, 6, Mon, 2)),
        fixed(year, 12, 25, "Christmas Day"),
        fixed(year, 12, 26, "Boxing Day"),
    ]
}

fn jp(year: i32) -> Vec<Holiday> {
    // Fixed-date Japanese holidays (a subset of the national calendar).
    vec![
        fixed(year, 1, 1, "New Year's Day"),
        fixed(year, 2, 11, "National Foundation Day"),
        fixed(year, 2, 23, "Emperor's Birthday"),
        fixed(year, 4, 29, "Showa Day"),
        fixed(year, 5, 3, "Constitution Memorial Day"),
        fixed(year, 5, 4, "Greenery Day"),
        fixed(year, 5, 5, "Children's Day"),
        fixed(year, 8, 11, "Mountain Day"),
        fixed(year, 11, 3, "Culture Day"),
        fixed(year, 11, 23, "Labour Thanksgiving Day"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easter_dates_are_correct() {
        assert_eq!(easter_sunday(2026).to_string(), "2026-04-05");
        assert_eq!(easter_sunday(2025).to_string(), "2025-04-20");
        assert_eq!(easter_sunday(2024).to_string(), "2024-03-31");
        assert_eq!(easter_sunday(2000).to_string(), "2000-04-23");
    }

    #[test]
    fn us_fixed_and_moveable_holidays() {
        let us = Holidays::for_country("US", 2026);
        let find = |name: &str| us.iter().find(|h| h.name == name).unwrap().date.to_string();
        assert_eq!(find("Christmas Day"), "2026-12-25");
        assert_eq!(find("Independence Day"), "2026-07-03"); // 4th is a Saturday, observed Friday
        assert_eq!(find("Thanksgiving Day"), "2026-11-26");
        assert_eq!(find("Memorial Day"), "2026-05-25");
        assert_eq!(find("Good Friday"), "2026-04-03");
        assert_eq!(find("Martin Luther King Jr. Day"), "2026-01-19");
    }

    #[test]
    fn gb_bank_holidays() {
        let gb = Holidays::for_country("GB", 2026);
        let find = |name: &str| gb.iter().find(|h| h.name == name).unwrap().date.to_string();
        assert_eq!(find("Easter Monday"), "2026-04-06");
        assert_eq!(find("Early May bank holiday"), "2026-05-04");
        assert_eq!(find("Spring bank holiday"), "2026-05-25");
        assert_eq!(find("Boxing Day"), "2026-12-28"); // 26th is a Saturday
    }

    #[test]
    fn de_and_fr_easter_dependents() {
        let de = Holidays::for_country("DE", 2026);
        assert!(de
            .iter()
            .any(|h| h.name == "Easter Monday" && h.date.to_string() == "2026-04-06"));
        let fr = Holidays::for_country("FR", 2026);
        assert!(fr
            .iter()
            .any(|h| h.name == "Ascension Day" && h.date.to_string() == "2026-05-14"));
        assert!(fr.iter().any(|h| h.name == "Bastille Day"));
    }

    #[test]
    fn is_holiday_and_on() {
        let christmas = NaiveDate::from_ymd_opt(2026, 12, 25).unwrap();
        assert!(Holidays::is_holiday("US", christmas));
        assert_eq!(Holidays::on("US", christmas).unwrap().name, "Christmas Day");
        assert!(!Holidays::is_holiday(
            "US",
            NaiveDate::from_ymd_opt(2026, 12, 24).unwrap()
        ));
    }

    #[test]
    fn unknown_country_returns_empty() {
        assert!(Holidays::for_country("ZZ", 2026).is_empty());
    }

    #[test]
    fn country_code_is_case_insensitive() {
        assert_eq!(
            Holidays::for_country("us", 2026).len(),
            Holidays::for_country("US", 2026).len()
        );
    }

    #[test]
    fn holidays_are_sorted_by_date() {
        for country in supported_countries() {
            let list = Holidays::for_country(country, 2026);
            assert!(!list.is_empty(), "{country} should have holidays");
            let mut sorted = list.clone();
            sorted.sort_by_key(|h| h.date);
            assert_eq!(list, sorted);
        }
    }
}
