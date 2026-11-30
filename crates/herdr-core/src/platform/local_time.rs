//! The local clock: its offset from UTC at a moment, daylight saving included.

/// Seconds east of UTC at `utc` (seconds since the epoch); 0 if the OS can't say.
#[cfg(unix)]
pub fn utc_offset_secs(utc: i64) -> i32 {
    // time_t as localtime_r takes it (named, it is deprecated on musl).
    let time = utc as _;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return 0;
    }
    tm.tm_gmtoff as i32
}

/// Seconds east of UTC at `utc` (seconds since the epoch); 0 if the OS can't say.
#[cfg(windows)]
pub fn utc_offset_secs(utc: i64) -> i32 {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{
        FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
    };
    // FILETIME counts 100 ns ticks from 1601.
    const FROM_1601: i64 = 11_644_473_600;
    let ticks = (utc + FROM_1601) * 10_000_000;
    let at = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let mut system: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
    let mut back = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let ok = unsafe {
        FileTimeToSystemTime(&at, &mut system) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &system, &mut local) != 0
            && SystemTimeToFileTime(&local, &mut back) != 0
    };
    if !ok {
        return 0;
    }
    let back = (i64::from(back.dwHighDateTime) << 32) | i64::from(back.dwLowDateTime);
    ((back - ticks) / 10_000_000) as i32
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_offset_is_whole_minutes_within_a_day() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        for at in [0, now, now + 180 * 86_400] {
            let offset = super::utc_offset_secs(at);
            assert!(offset.abs() <= 14 * 3600 && offset % 60 == 0, "{offset}");
        }
    }
}
