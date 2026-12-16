use std::cmp::Ordering;

use chrono::{Datelike, NaiveDate, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

/// A date in which each part can be unknown (0). An unknown part sorts after each known part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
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

    /// Reads a date that the user typed: nothing, `YYYY`, `YYYY-MM`, or `YYYY-MM-DD`.
    pub fn from_input(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return Some(Self::default());
        }
        let parts: Option<Vec<u32>> = text
            .split('-')
            .map(|p| p.parse().ok().filter(|n| *n > 0))
            .collect();
        let (year, month, day) = match parts?[..] {
            [year] => (year, 0, 0),
            [year, month] => (year, month, 0),
            [year, month, day] => (year, month, day),
            _ => return None,
        };
        let valid = (1900..=9999).contains(&year)
            && NaiveDate::from_ymd_opt(year as i32, month.max(1), day.max(1)).is_some();
        valid.then(|| Self::new(year as u16, month as u8, day as u8))
    }

    /// The text that `from_input` reads.
    pub fn to_input(self) -> String {
        match self {
            Self { year: 0, .. } => String::new(),
            Self { month: 0, .. } => format!("{:04}", self.year),
            Self { day: 0, .. } => format!("{:04}-{:02}", self.year, self.month),
            _ => format!("{:04}-{:02}-{:02}", self.year, self.month, self.day),
        }
    }

    /// The current date of the user.
    pub fn today() -> Self {
        chrono::Local::now().date_naive().into()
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

    // [unit->REQ-EDIT-ENTRY]
    #[test]
    fn reads_the_dates_that_the_user_types() {
        for text in ["", "2024", "2024-05", "2024-02-29"] {
            assert_eq!(FuzzyDate::from_input(text).unwrap().to_input(), text);
        }
        for text in [
            "x",
            "24",
            "2024-13",
            "2024-00",
            "2023-02-29",
            "2024-05-01-1",
            "2024-5-",
        ] {
            assert_eq!(FuzzyDate::from_input(text), None, "{text}");
        }
    }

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
