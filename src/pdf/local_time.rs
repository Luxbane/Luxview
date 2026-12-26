//! The user's local time zone: converting a UTC moment to local time, and
//! reading the current local time.

use super::properties::PdfDate;

#[cfg(windows)]
mod system {
    /// The Windows `SYSTEMTIME` structure.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct SystemTime {
        pub year: u16,
        pub month: u16,
        pub day_of_week: u16,
        pub day: u16,
        pub hour: u16,
        pub minute: u16,
        pub second: u16,
        pub milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn SystemTimeToTzSpecificLocalTime(
            time_zone: *const core::ffi::c_void,
            universal: *const SystemTime,
            local: *mut SystemTime,
        ) -> i32;
        pub fn GetLocalTime(local: *mut SystemTime);
    }
}

/// `utc` as local time on this computer, with the daylight-saving rules that
/// applied on that date. `None` when the system cannot convert it.
#[cfg(windows)]
pub fn utc_to_local(utc: PdfDate) -> Option<PdfDate> {
    use system::{SystemTime, SystemTimeToTzSpecificLocalTime};

    let universal = SystemTime {
        year: u16::try_from(utc.year).ok()?,
        month: utc.month as u16,
        day: utc.day as u16,
        hour: utc.hour as u16,
        minute: utc.minute as u16,
        second: utc.second as u16,
        ..SystemTime::default()
    };
    let mut local = SystemTime::default();
    // SAFETY: both pointers refer to valid, properly initialised structs that
    // live for the whole call; a null time zone means "the current one".
    let ok = unsafe { SystemTimeToTzSpecificLocalTime(core::ptr::null(), &universal, &mut local) };
    (ok != 0).then(|| PdfDate {
        year: u32::from(local.year),
        month: u32::from(local.month),
        day: u32::from(local.day),
        hour: u32::from(local.hour),
        minute: u32::from(local.minute),
        second: u32::from(local.second),
        offset_minutes: None,
    })
}

/// Without a system call to ask, the time is left as it is.
#[cfg(not(windows))]
pub fn utc_to_local(_utc: PdfDate) -> Option<PdfDate> {
    None
}

/// The current local time as `(hour, minute)`.
#[cfg(windows)]
pub fn now_hour_minute() -> Option<(u32, u32)> {
    use system::{GetLocalTime, SystemTime};

    let mut now = SystemTime::default();
    // SAFETY: `now` is a valid struct that lives for the whole call.
    unsafe { GetLocalTime(&mut now) };
    (now.hour < 24 && now.minute < 60).then_some((u32::from(now.hour), u32::from(now.minute)))
}

#[cfg(not(windows))]
pub fn now_hour_minute() -> Option<(u32, u32)> {
    None
}

/// `20:25`, or `--:--` when the clock cannot be read.
pub fn format_clock(time: Option<(u32, u32)>) -> String {
    match time {
        Some((hour, minute)) => format!("{hour:02}:{minute:02}"),
        None => "--:--".to_owned(),
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn formats_the_clock_with_leading_zeros() {
        assert_eq!(format_clock(Some((20, 25))), "20:25");
        assert_eq!(format_clock(Some((7, 5))), "07:05");
        assert_eq!(format_clock(Some((0, 0))), "00:00");
        assert_eq!(format_clock(None), "--:--");
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn utc(year: u32, month: u32, day: u32, hour: u32) -> PdfDate {
        PdfDate {
            year,
            month,
            day,
            hour,
            minute: 35,
            second: 48,
            offset_minutes: None,
        }
    }

    #[test]
    fn local_time_is_within_a_day_of_utc_and_keeps_minutes_and_seconds() {
        for date in [utc(2026, 9, 3, 6), utc(2026, 1, 15, 23), utc(2024, 2, 29, 0)] {
            let local = utc_to_local(date).expect("the system converts it");
            let difference = local.minutes_since_epoch() - date.minutes_since_epoch();
            // Real time zones are between UTC-12 and UTC+14.
            assert!((-12 * 60..=14 * 60).contains(&difference), "{date:?} -> {local:?}");
            // Zones differ from UTC by whole minutes, and seconds never change.
            assert_eq!(local.second, date.second);
            assert_eq!(difference.rem_euclid(15), 0, "offsets are multiples of 15 minutes");
        }
    }

    #[test]
    fn the_current_time_is_a_real_time_of_day() {
        let (hour, minute) = now_hour_minute().expect("the system clock can be read");
        assert!(hour < 24 && minute < 60);
    }
}
