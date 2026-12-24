//! Telling a device that went away from one that failed, and waiting longer between tries.

use std::time::{Duration, Instant};

/// System error codes in a message, written `(0x000001B1)` or `(os error 433)`.
pub fn os_codes(text: &str) -> Vec<u32> {
    let mut codes = Vec::new();
    for (i, _) in text.match_indices('(') {
        let rest = &text[i + 1..];
        let Some(end) = rest.find(')') else { continue };
        let inner = &rest[..end];
        let code = match inner.strip_prefix("0x") {
            Some(hex) if hex.len() == 8 => u32::from_str_radix(hex, 16).ok(),
            Some(_) => None,
            None => inner
                .strip_prefix("os error ")
                .and_then(|n| n.parse().ok()),
        };
        codes.extend(code);
    }
    codes
}

/// ERROR_GEN_FAILURE, ERROR_DEV_NOT_EXIST, ERROR_NO_SUCH_DEVICE, ERROR_DEVICE_NOT_CONNECTED, ERROR_DEVICE_REMOVED
#[cfg(not(target_os = "linux"))]
const GONE: [u32; 5] = [31, 55, 433, 1167, 1617];
/// EIO, ENXIO, ENODEV, EPROTO, ESHUTDOWN
#[cfg(target_os = "linux")]
const GONE: [u32; 5] = [5, 6, 19, 71, 108];

/// A device that was unplugged, went to sleep or moved to another connection.
pub fn unplugged(text: &str) -> bool {
    os_codes(text).iter().any(|c| GONE.contains(c))
}

/// Waits that double after each failure, up to a ceiling, and start over after a success.
#[derive(Clone, Debug)]
pub struct Backoff {
    first: Duration,
    most: Duration,
    wait: Duration,
    not_before: Option<Instant>,
}

impl Backoff {
    pub fn new(first: Duration, most: Duration) -> Backoff {
        Backoff {
            first,
            most,
            wait: first,
            not_before: None,
        }
    }

    pub fn ready(&self, now: Instant) -> bool {
        self.not_before.is_none_or(|at| now >= at)
    }

    pub fn failed(&mut self, now: Instant) {
        self.not_before = Some(now + self.wait);
        self.wait = (self.wait * 2).min(self.most);
    }

    pub fn reset(&mut self) {
        self.wait = self.first;
        self.not_before = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "linux")]
    fn a_missing_device_counts_as_unplugged() {
        assert!(unplugged("G512: No such device (os error 19)"));
        assert!(!unplugged("G512: Connection timed out (os error 110)"));
    }

    #[test]
    #[cfg(windows)]
    fn the_reported_dropouts_count_as_unplugged() {
        for text in [
            "Logitech G515 Lightspeed TKL (cable): function 0x17: hidapi error: hid_write/GetOverlappedResult: (0x000001B1) A device which does not exist was specified.",
            "Logitech G515 Lightspeed TKL (cable): function 0x17: hidapi error: hid_write/GetOverlappedResult: (0x0000001F) A device attached to the system is not functioning.",
            "G502 HERO Gaming Mouse: hidapi error: hid_write/GetOverlappedResult: (0x0000001F) A device attached to the system is not functioning.",
            "G512: WriteFile: (0x0000048F) The device is not connected.",
            "Corsair Vengeance RGB DDR5: Foi especificado um dispositivo inexistente. (os error 433)",
            "write failed (os error 1617)",
        ] {
            assert!(unplugged(text), "{text}");
        }
    }

    #[test]
    fn protocol_failures_are_not_unplugged() {
        for text in [
            "G515 (cable): function 0x17: error 0x05",
            "expected 10 colours, got 4",
            "hid_write: (0x00000057) The parameter is incorrect.",
            "no reply (os error 121)",
            "function (0x1B1)",
            "(0x000001B1",
        ] {
            assert!(!unplugged(text), "{text}");
        }
    }

    #[test]
    fn both_spellings_give_the_code() {
        assert_eq!(os_codes("a (0x0000048F) b (os error 433) (x)"), [1167, 433]);
    }

    #[test]
    fn waits_double_up_to_the_ceiling_and_reset() {
        let mut b = Backoff::new(Duration::from_secs(1), Duration::from_secs(4));
        let t = Instant::now();
        assert!(b.ready(t));
        b.failed(t);
        assert!(!b.ready(t + Duration::from_millis(999)));
        assert!(b.ready(t + Duration::from_secs(1)));
        let t = t + Duration::from_secs(1);
        b.failed(t);
        assert!(!b.ready(t + Duration::from_millis(1999)));
        b.failed(t);
        b.failed(t);
        assert!(b.ready(t + Duration::from_secs(4)));
        assert!(!b.ready(t + Duration::from_millis(3999)));
        b.reset();
        assert!(b.ready(t));
        b.failed(t);
        assert!(b.ready(t + Duration::from_secs(1)));
    }
}
