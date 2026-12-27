use web_time::{SystemTime, UNIX_EPOCH};

const SECONDS_IN_DAY: u64 = 86_400;
pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
pub const WEEKDAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Default for Date {
    fn default() -> Date {
        Date::new(1970, 1, 1)
    }
}

impl Date {
    pub const fn new(year: i32, month: u32, day: u32) -> Date {
        Date { year, month, day }
    }

    pub fn today() -> Date {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Date::from_days((since.as_secs() / SECONDS_IN_DAY) as i64)
    }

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
        let shifted = days + 719_468;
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
        Date::from_days(self.days() + days)
    }

    pub fn plus_months(self, months: i32) -> Date {
        let whole = self.year * 12 + self.month as i32 - 1 + months;
        let (year, month) = (whole.div_euclid(12), whole.rem_euclid(12) as u32 + 1);
        Date { year, month, day: self.day.min(days_in(year, month)) }
    }

    pub fn weekday(self) -> usize {
        (self.days() + 4).rem_euclid(7) as usize
    }

    pub fn month_name(self) -> &'static str {
        MONTHS[(self.month as usize - 1) % 12]
    }

    pub fn weekday_name(self) -> &'static str {
        WEEKDAYS[self.weekday()]
    }

    pub fn short(self) -> String {
        format!("{} {} {}", self.day, &self.month_name()[..3], self.year)
    }

    pub fn long(self) -> String {
        format!("{}, {} {} {}", self.weekday_name(), self.day, self.month_name(), self.year)
    }
}

pub fn days_in(year: i32, month: u32) -> u32 {
    let first = Date::new(year, month, 1);
    let next = if month == 12 { Date::new(year + 1, 1, 1) } else { Date::new(year, month + 1, 1) };
    (next.days() - first.days()) as u32
}

#[cfg(test)]
mod tests {
    use super::{Date, days_in};

    #[test]
    fn days_count_both_ways_across_centuries() {
        for days in (-800_000..800_000).step_by(37) {
            assert_eq!(Date::from_days(days).days(), days);
        }
        assert_eq!(Date::new(1970, 1, 1).days(), 0);
        assert_eq!(Date::new(2000, 3, 1).days(), 11_017);
    }

    #[test]
    fn weekdays_and_leap_years() {
        assert_eq!(Date::new(2024, 2, 29).weekday_name(), "Thursday");
        assert_eq!(Date::new(1969, 12, 31).weekday_name(), "Wednesday");
        assert_eq!([days_in(2024, 2), days_in(2023, 2), days_in(1900, 2), days_in(2000, 2)], [29, 28, 28, 29]);
    }

    #[test]
    fn a_month_on_from_the_thirty_first_stays_in_the_next_month() {
        assert_eq!(Date::new(2024, 1, 31).plus_months(1), Date::new(2024, 2, 29));
        assert_eq!(Date::new(2024, 1, 31).plus_months(-2), Date::new(2023, 11, 30));
        assert_eq!(Date::new(2023, 12, 15).plus_months(1), Date::new(2024, 1, 15));
    }
}
