//! UTC dates, without a date library.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A moment in UTC, to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Utc {
    year: u64,
    month: u64,
    day: u64,
    second: u64,
}

impl Utc {
    /// The current moment.
    pub fn now() -> Self {
        SystemTime::now().into()
    }

    /// The moment `seconds` after 1970-01-01.
    pub fn at(seconds: u64) -> Self {
        // Years counted from March, so that the leap day ends them; 719 468 days before 1970.
        let days = seconds / 86_400 + 719_468;
        let era = days / 146_097;
        let day_of_era = days % 146_097;
        let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let from_march = (5 * day_of_year + 2) / 153;
        let month = if from_march < 10 { from_march + 3 } else { from_march - 9 };
        Self {
            year: era * 400 + year_of_era + u64::from(month <= 2),
            month,
            day: day_of_year - (153 * from_march + 2) / 5 + 1,
            second: seconds % 86_400,
        }
    }

    /// `2026-12-31T21:40:05Z`.
    pub fn iso(self) -> String {
        let (h, m, s) = self.time();
        format!("{:04}-{:02}-{:02}T{h:02}:{m:02}:{s:02}Z", self.year, self.month, self.day)
    }

    /// `20261231-214005`, for a file name.
    pub fn compact(self) -> String {
        let (h, m, s) = self.time();
        format!("{:04}{:02}{:02}-{h:02}{m:02}{s:02}", self.year, self.month, self.day)
    }

    fn time(self) -> (u64, u64, u64) {
        (self.second / 3_600, self.second / 60 % 60, self.second % 60)
    }
}

/// The hour and minute on the clock of the PC.
#[cfg(windows)]
pub fn local_time() -> (u16, u16) {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    let mut now = SYSTEMTIME::default();
    // SAFETY: `now` is valid for the call.
    unsafe { GetLocalTime(&mut now) };
    (now.wHour, now.wMinute)
}

/// The hour and minute in UTC: only the window, which Windows alone has, shows them.
#[cfg(not(windows))]
pub fn local_time() -> (u16, u16) {
    let (hour, minute, _) = Utc::now().time();
    (hour as u16, minute as u16)
}

impl From<SystemTime> for Utc {
    fn from(time: SystemTime) -> Self {
        Self::at(time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_known_moments() {
        assert_eq!(Utc::at(0).iso(), "1970-01-01T00:00:00Z");
        assert_eq!(Utc::at(951_782_400).iso(), "2000-02-29T00:00:00Z");
        assert_eq!(Utc::at(1_709_251_199).iso(), "2024-02-29T23:59:59Z");
        assert_eq!(Utc::at(1_735_689_600).compact(), "20250101-000000");
    }
}
