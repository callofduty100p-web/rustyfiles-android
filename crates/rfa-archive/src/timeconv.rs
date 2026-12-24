// Adapted from gelenmedya/rustyfiles crates/rf-archive/src/timeconv.rs @ 2fab328136c265ca2cedc6781af96cbe281e33af (MIT, (c) 2026 Özer Güzel; see LICENSE.upstream).
// Modified for RustyFiles for Android (WP-5): removed the Win32 branch and its `unsafe` blocks;
// the portable `chrono::Local` branch is used on every platform (Android TZ / host tests).
//! Time conversions. ZIP stores DOS local time (no zone), so we convert through the local
//! time zone (via `chrono`, which reads TZ / /etc/localtime / Android's zoneinfo) to match what
//! file managers show.

use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone, Timelike};

pub fn unix_ms(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_millis() as i64,
        Err(e) => -(e.duration().as_millis() as i64),
    }
}

/// DOS local time fields -> `SystemTime` (UTC based). In the hour a DST change repeats,
/// the earlier instant wins, like Windows.
pub fn dos_local_to_systemtime(
    y: u16,
    mo: u8,
    d: u8,
    h: u8,
    mi: u8,
    s: u8,
) -> Option<SystemTime> {
    let naive = NaiveDate::from_ymd_opt(y as i32, mo as u32, d as u32)?
        .and_hms_opt(h as u32, mi as u32, s as u32)?;
    let local = Local.from_local_datetime(&naive).earliest()?;
    Some(local.into())
}

/// `SystemTime` -> local (year, month, day, hour, minute, second).
pub fn systemtime_to_local_fields(t: SystemTime) -> Option<(u16, u8, u8, u8, u8, u8)> {
    let l: DateTime<Local> = t.into();
    let y = u16::try_from(l.year()).ok()?;
    Some((
        y,
        l.month() as u8,
        l.day() as u8,
        l.hour() as u8,
        l.minute() as u8,
        l.second() as u8,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dos_roundtrip_is_consistent_with_local_fields() {
        let t = dos_local_to_systemtime(2024, 6, 15, 12, 30, 44).unwrap();
        let (y, mo, d, h, mi, s) = systemtime_to_local_fields(t).unwrap();
        assert_eq!((y, mo, d, h, mi, s), (2024, 6, 15, 12, 30, 44));
    }

    #[test]
    fn invalid_dos_fields_are_none_not_panic() {
        assert!(dos_local_to_systemtime(0, 0, 0, 0, 0, 0).is_none());
        assert!(dos_local_to_systemtime(2024, 13, 40, 25, 61, 61).is_none());
    }

    #[test]
    fn unix_ms_handles_both_sides_of_epoch() {
        assert_eq!(unix_ms(UNIX_EPOCH), 0);
        assert_eq!(unix_ms(UNIX_EPOCH + Duration::from_millis(1234)), 1234);
        assert_eq!(unix_ms(UNIX_EPOCH - Duration::from_millis(5)), -5);
    }
}
