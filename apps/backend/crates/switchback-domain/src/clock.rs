//! Deterministic time abstraction for domain logic and user-timezone calculations.

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;

/// Time abstraction injected into services so tests run deterministically.
pub trait Clock: Send + Sync {
    /// Returns the current instant in UTC.
    fn now_utc(&self) -> DateTime<Utc>;

    /// Returns the current local calendar date in the supplied IANA timezone.
    fn today_in_tz(&self, tz: Tz) -> NaiveDate {
        self.now_utc().with_timezone(&tz).date_naive()
    }
}

/// Production clock backed by the operating system UTC clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl SystemClock {
    /// Constructs a new [`SystemClock`].
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl Clock for SystemClock {
    fn now_utc(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Fixed clock for deterministic unit tests and seeded local environments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedClock {
    now: DateTime<Utc>,
}

impl FixedClock {
    /// Constructs a [`FixedClock`] pinned to `now`.
    #[must_use]
    pub const fn new(now: DateTime<Utc>) -> Self {
        Self { now }
    }
}

impl Clock for FixedClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn test_fixed_clock_today_in_tz_handles_negative_offset_day_boundary() {
        let instant = Utc.with_ymd_and_hms(2026, 12, 31, 3, 30, 0).unwrap();
        let clock = FixedClock::new(instant);

        assert_eq!(
            clock.today_in_tz(Tz::UTC),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
        assert_eq!(
            clock.today_in_tz(Tz::America__Denver),
            NaiveDate::from_ymd_opt(2026, 12, 30).unwrap()
        );
    }

    #[test]
    fn test_fixed_clock_today_in_tz_handles_positive_offset_day_boundary() {
        let instant = Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap();
        let clock = FixedClock::new(instant);

        assert_eq!(
            clock.today_in_tz(Tz::Asia__Jakarta),
            NaiveDate::from_ymd_opt(2027, 1, 1).unwrap()
        );
    }

    #[test]
    fn test_system_clock_returns_valid_utc_timestamp() {
        let before = Utc::now();
        let sample = SystemClock::new().now_utc();
        let after = Utc::now();

        assert!(sample >= before && sample <= after);
    }
}
