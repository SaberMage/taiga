use std::cmp::Ordering;

use chrono::{Datelike, NaiveDate, TimeDelta, Utc};

/// A date in which each part can be unknown (0). An unknown part sorts after each known part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FuzzyDate {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

impl FuzzyDate {
    pub fn new(year: u16, month: u8, day: u8) -> Self {
        Self { year, month, day }
    }

    /// Reads `YYYY-MM-DD`. A part that is not a number is unknown.
    pub fn parse(text: &str) -> Self {
        let mut parts = text.trim().splitn(3, '-');
        let mut next = || parts.next().unwrap_or_default();
        Self {
            year: next().parse().unwrap_or(0),
            month: next().parse().unwrap_or(0),
            day: next().parse().unwrap_or(0),
        }
    }

    /// The current date in Japan, where the broadcast dates apply.
    pub fn today_in_japan() -> Self {
        (Utc::now() + TimeDelta::hours(9)).date_naive().into()
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    /// The exact date, if all parts are known and valid.
    pub fn exact(self) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.year.into(), self.month.into(), self.day.into())
            .filter(|_| self.year > 0)
    }
}

impl From<NaiveDate> for FuzzyDate {
    fn from(date: NaiveDate) -> Self {
        Self::new(date.year() as u16, date.month() as u8, date.day() as u8)
    }
}

impl Ord for FuzzyDate {
    fn cmp(&self, other: &Self) -> Ordering {
        let key = |d: &Self| {
            (
                (d.year == 0, d.year),
                (d.month == 0, d.month),
                (d.day == 0, d.day),
            )
        };
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for FuzzyDate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_parts_sort_last() {
        let d = FuzzyDate::parse;
        assert_eq!(d("2024-05-00"), FuzzyDate::new(2024, 5, 0));
        assert!(d("").is_empty() && d("0000-00-00").is_empty());
        assert!(d("2024-05-31") < d("2024-05-00"));
        assert!(d("2024-12-31") < d("2024-00-00"));
        assert!(d("2024-00-00") < d("0000-00-00"));
        assert!(d("2024-05-00").exact().is_none());
    }
}
