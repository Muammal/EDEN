//! Local dates and times, through Windows, which knows the time zone and
//! daylight saving. Moments are seconds since 1970.

use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx,
    TzSpecificLocalTimeToSystemTimeEx,
};

pub const DAY: i64 = 86_400;
/// From 1601, where Windows starts counting, to 1970.
const EPOCH: i64 = 11_644_473_600;
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

const MONTHS: [&str; 12] = [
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

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// A date and time on the user's clock.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Local {
    /// Days since 1970. Day 0 was a Thursday.
    day: i64,
    pub minute: i64,
    second: i64,
}

impl Local {
    pub fn of(moment: i64) -> Option<Self> {
        let mut local = SYSTEMTIME::default();
        // SAFETY: both structures live for the whole call. `None` is the user's time zone.
        unsafe { SystemTimeToTzSpecificLocalTimeEx(None, &split(moment)?, &mut local) }.ok()?;
        let seconds = join(&local)?;
        Some(Self {
            day: seconds.div_euclid(DAY),
            minute: seconds.rem_euclid(DAY) / 60,
            second: seconds.rem_euclid(60),
        })
    }

    /// Reads "2026-12-31 14:00". Rejects dates that do not exist.
    pub fn parse(text: &str) -> Option<Self> {
        let (date, time) = text.trim().split_once([' ', 'T'])?;
        let numbers = |text: &str, mark: char| -> Option<Vec<u16>> {
            text.split(mark).map(|n| n.parse().ok()).collect()
        };
        let (date, time) = (numbers(date, '-')?, numbers(time, ':')?);
        let (&[year, month, day], &[hour, minute, ..]) = (date.as_slice(), time.as_slice()) else {
            return None;
        };
        let seconds = join(&SYSTEMTIME {
            wYear: year,
            wMonth: month,
            wDay: day,
            wHour: hour,
            wMinute: minute,
            ..Default::default()
        })?;
        Some(Self {
            day: seconds.div_euclid(DAY),
            minute: seconds.rem_euclid(DAY) / 60,
            second: 0,
        })
    }

    /// So many days after 1 January 1970, at this second of the day.
    pub fn on(day: i64, second: i64) -> Self {
        Self {
            day: day + second.div_euclid(DAY),
            minute: second.rem_euclid(DAY) / 60,
            second: second.rem_euclid(60),
        }
    }

    pub fn moment(self) -> Option<i64> {
        let local = split(self.day * DAY + self.minute * 60 + self.second)?;
        let mut world = SYSTEMTIME::default();
        // SAFETY: as in `of`.
        unsafe { TzSpecificLocalTimeToSystemTimeEx(None, &local, &mut world) }.ok()?;
        join(&world)
    }

    /// The same day at another time, or a later day.
    pub fn at(self, minute: i64, days_later: i64) -> Self {
        Self {
            day: self.day + days_later,
            minute,
            second: 0,
        }
    }

    /// The same day so many months later, unless that month is too short.
    pub fn months_later(self, months: i64) -> Option<Self> {
        let mut date = split(self.day * DAY)?;
        let month = i64::from(date.wYear) * 12 + i64::from(date.wMonth) - 1 + months;
        date.wYear = u16::try_from(month.div_euclid(12)).ok()?;
        date.wMonth = month.rem_euclid(12) as u16 + 1;
        Some(Self {
            day: join(&date)?.div_euclid(DAY),
            ..self
        })
    }

    /// "2026-12-31 14:00", which `parse` reads.
    pub fn stamp(self) -> String {
        let date = split(self.day * DAY).unwrap_or_default();
        format!(
            "{}-{:02}-{:02} {}",
            date.wYear,
            date.wMonth,
            date.wDay,
            self.time()
        )
    }

    pub fn is_weekend(self) -> bool {
        matches!(self.weekday(), 0 | 6)
    }

    fn weekday(self) -> usize {
        (self.day + 4).rem_euclid(7) as usize
    }

    pub fn time(self) -> String {
        format!("{:02}:{:02}", self.minute / 60, self.minute % 60)
    }

    /// "Thursday, 31 December"
    pub fn spoken_date(self) -> String {
        let date = split(self.day * DAY).unwrap_or_default();
        let month = MONTHS[usize::from(date.wMonth.clamp(1, 12)) - 1];
        format!("{}, {} {month}", DAYS[self.weekday()], date.wDay)
    }

    /// "Thursday, 2026-12-31, 14:00"
    pub fn full(self) -> String {
        let date = split(self.day * DAY).unwrap_or_default();
        format!(
            "{}, {}-{:02}-{:02}, {}",
            DAYS[self.weekday()],
            date.wYear,
            date.wMonth,
            date.wDay,
            self.time()
        )
    }
}

pub fn full(moment: i64) -> String {
    Local::of(moment).map_or_else(|| "an unknown time".into(), Local::full)
}

/// "2 hours 5 minutes"
pub fn length(seconds: i64) -> String {
    let count = |n: i64, unit: &str| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
    let both = |big: String, n: i64, unit: &str| {
        if n == 0 {
            big
        } else {
            format!("{big} {}", count(n, unit))
        }
    };
    match seconds.max(0) {
        s @ 0..60 => count(s, "second"),
        s @ 60..3600 => both(count(s / 60, "minute"), s % 60, "second"),
        s if s < DAY => both(count(s / 3600, "hour"), s % 3600 / 60, "minute"),
        s => both(count(s / DAY, "day"), s % DAY / 3600, "hour"),
    }
}

fn split(seconds: i64) -> Option<SYSTEMTIME> {
    let ticks = u64::try_from(seconds.checked_add(EPOCH)?.checked_mul(10_000_000)?).ok()?;
    let file = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut time = SYSTEMTIME::default();
    // SAFETY: both structures live for the whole call.
    unsafe { FileTimeToSystemTime(&file, &mut time) }.ok()?;
    Some(time)
}

fn join(time: &SYSTEMTIME) -> Option<i64> {
    let mut file = FILETIME::default();
    // SAFETY: both structures live for the whole call.
    unsafe { SystemTimeToFileTime(time, &mut file) }.ok()?;
    let ticks = (u64::from(file.dwHighDateTime) << 32) | u64::from(file.dwLowDateTime);
    Some((ticks / 10_000_000) as i64 - EPOCH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_survive_the_way_to_the_users_clock_and_back() {
        // Once in winter and once in summer.
        for moment in [1_798_650_000, 1_782_900_061] {
            assert_eq!(Local::of(moment).unwrap().moment(), Some(moment));
        }
    }

    #[test]
    fn reads_and_writes_dates() {
        let t = Local::parse("2026-12-31T14:05").unwrap();
        assert_eq!(t.full(), "Thursday, 2026-12-31, 14:05");
        assert_eq!(t.spoken_date(), "Thursday, 31 December");
        assert_eq!(t.at(8 * 60, 2).full(), "Saturday, 2027-01-02, 08:00");
        assert!(t.at(0, 2).is_weekend() && !t.is_weekend());
        for bad in [
            "2026-02-30 10:00",
            "2026-12-31",
            "tomorrow",
            "2026-12-31 25:00",
        ] {
            assert_eq!(Local::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn says_how_long() {
        assert_eq!(length(90), "1 minute 30 seconds");
        assert_eq!(length(7500), "2 hours 5 minutes");
        assert_eq!(length(DAY), "1 day");
    }
}
