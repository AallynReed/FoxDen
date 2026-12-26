//! The local time of day.

fn now() -> libc::tm {
    // SAFETY: localtime_r only writes the struct it is given.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut out: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut out);
        out
    }
}

/// Hours, minutes and seconds.
pub fn clock() -> (u16, u16, u16) {
    let t = now();
    (t.tm_hour as u16, t.tm_min as u16, t.tm_sec as u16)
}

/// Milliseconds to add to UTC.
pub fn offset_ms() -> i64 {
    now().tm_gmtoff * 1000
}
