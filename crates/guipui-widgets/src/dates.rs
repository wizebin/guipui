//! Days, for `date_picker`.

use web_time::{SystemTime, UNIX_EPOCH};

const SECONDS_IN_DAY: i64 = 86_400;

const FURTHEST: i32 = 999_999;

/// A day of the calendar most of the world uses, counted back before it began too. It's always one there is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u32,
    day: u32,
}

impl Default for Date {
    fn default() -> Date {
        Date { year: 1970, month: 1, day: 1 }
    }
}

impl Date {
    /// Months and days count from 1. There's none for a day that doesn't exist, such as the 31st of February, or that's
    /// further than a million years away.
    pub const fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        if year < -FURTHEST || year > FURTHEST || day == 0 || day > days_in(year, month) {
            return None;
        }
        Some(Date { year, month, day })
    }

    pub const fn year(self) -> i32 {
        self.year
    }

    /// From 1.
    pub const fn month(self) -> u32 {
        self.month
    }

    /// From 1.
    pub const fn day(self) -> u32 {
        self.day
    }

    /// Today, `minutes` ahead of UTC. The standard library doesn't know how far ahead the person is, so ask a crate that
    /// does, or read the day from one and use `Date::new`.
    pub fn today(minutes: i32) -> Date {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Date::from_days((since.as_secs() as i64 + i64::from(minutes) * 60).div_euclid(SECONDS_IN_DAY))
    }

    /// How many days after the first of January 1970.
    pub fn days(self) -> i64 {
        let year = i64::from(self.year) - i64::from(self.month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let month = i64::from((self.month + 9) % 12);
        let day_of_year = (153 * month + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    pub fn from_days(days: i64) -> Date {
        let most = i64::from(FURTHEST) * 365;
        let shifted = days.clamp(-most, most) + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
        let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 } as u32;
        Date { year: (year_of_era + era * 400 + i64::from(month <= 2)) as i32, month, day }
    }

    pub fn plus_days(self, days: i64) -> Date {
        Date::from_days(self.days().saturating_add(days))
    }

    /// The last of the month where it has no such day.
    pub fn plus_months(self, months: i32) -> Date {
        let whole = (self.year * 12 + self.month as i32 - 1).saturating_add(months);
        let year = whole.div_euclid(12).clamp(-FURTHEST, FURTHEST);
        let month = whole.rem_euclid(12) as u32 + 1;
        Date { year, month, day: self.day.min(days_in(year, month)) }
    }

    /// 0 is Sunday.
    pub fn weekday(self) -> usize {
        (self.days() + 4).rem_euclid(7) as usize
    }
}

/// How many days a month has, which is none if there's no such month.
pub const fn days_in(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{Date, days_in};

    fn date(year: i32, month: u32, day: u32) -> Date {
        Date::new(year, month, day).unwrap()
    }

    #[test]
    fn there_are_no_days_that_are_not_in_the_calendar() {
        for (year, month, day) in
            [(2026, 13, 1), (2026, 0, 1), (2026, 2, 31), (2026, 1, 0), (1900, 2, 29), (i32::MAX, 1, 1)]
        {
            assert_eq!(Date::new(year, month, day), None, "{year}-{month}-{day}");
        }
        assert_eq!(date(2024, 2, 29).plus_days(i64::MAX).plus_months(i32::MAX).month(), 8);
    }

    #[test]
    fn days_count_both_ways_across_centuries() {
        for days in (-800_000..800_000).step_by(37) {
            assert_eq!(Date::from_days(days).days(), days);
        }
        assert_eq!(date(1970, 1, 1).days(), 0);
        assert_eq!(date(2000, 3, 1).days(), 11_017);
    }

    #[test]
    fn weekdays_and_leap_years() {
        assert_eq!([date(2024, 2, 29).weekday(), date(1969, 12, 31).weekday()], [4, 3]);
        assert_eq!([days_in(2024, 2), days_in(2023, 2), days_in(1900, 2), days_in(2000, 2)], [29, 28, 28, 29]);
    }

    #[test]
    fn a_month_on_from_the_thirty_first_stays_in_the_next_month() {
        assert_eq!(date(2024, 1, 31).plus_months(1), date(2024, 2, 29));
        assert_eq!(date(2024, 1, 31).plus_months(-2), date(2023, 11, 30));
        assert_eq!(date(2023, 12, 15).plus_months(1), date(2024, 1, 15));
    }
}
