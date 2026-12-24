//! HID access through hidraw. The hidapi backend gives every collection a path and pads reports.

use std::collections::BTreeSet;
use std::ffi::CString;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use hidapi::{BusType, HidApi, HidDevice};

use super::Coll;

fn api() -> Option<HidApi> {
    HidApi::disable_device_discovery();
    HidApi::new().ok()
}

pub fn list_now() -> Vec<Coll> {
    hidapi::devices()
        .iter()
        .map(|d| {
            let reports = hidapi::collection(d.path()).unwrap_or_default();
            Coll {
                path: d.path().to_string_lossy().into_owned(),
                vid: d.vendor_id(),
                pid: d.product_id(),
                iface: d.interface_number(),
                page: d.usage_page(),
                usage: d.usage(),
                in_len: reports.input_len(),
                out_len: reports.output_len(),
                feat_len: reports.feature_len(),
                product: d.product_string().unwrap_or_default().to_string(),
                serial: d.serial_number().unwrap_or_default().to_string(),
                bluetooth: matches!(d.bus_type(), BusType::Bluetooth),
            }
        })
        .collect()
}

/// An open HID collection.
pub struct Dev {
    hid: HidDevice,
    pub coll: Coll,
}

impl Dev {
    /// Read and write.
    pub fn open(c: &Coll) -> Option<Self> {
        let path = CString::new(c.path.as_str()).ok()?;
        Some(Self {
            hid: api()?.open_path(&path).ok()?,
            coll: c.clone(),
        })
    }

    pub fn open_read_only(c: &Coll) -> Option<Self> {
        Self::open(c)
    }

    pub fn open_feature_only(c: &Coll) -> Option<Self> {
        Self::open(c)
    }

    pub fn write(&self, data: &[u8]) -> bool {
        self.hid.write(data).is_ok()
    }

    /// The kernel has its own limit on how long a write takes.
    pub fn write_timeout(&self, data: &[u8], _timeout: Duration) -> bool {
        self.write(data)
    }

    /// One input report, or `None` on timeout or error.
    pub fn read(&self, timeout: Duration) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; (self.coll.in_len as usize).max(65)];
        let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
        let n = self
            .hid
            .read_timeout(&mut buf, ms)
            .ok()
            .filter(|&n| n > 0)?;
        buf.truncate(n);
        Some(buf)
    }

    /// For collections without an interrupt OUT pipe: sends over the control pipe, then reads.
    pub fn set_output_and_read(&self, data: &[u8], timeout: Duration) -> Option<Vec<u8>> {
        self.hid.send_output_report(data).ok()?;
        self.read(timeout)
    }

    /// Drops queued input reports. The kernel keeps at most 64.
    pub fn flush(&self) {
        let mut buf = [0u8; 65];
        for _ in 0..64 {
            if !matches!(self.hid.read_timeout(&mut buf, 0), Ok(n) if n > 0) {
                break;
            }
        }
    }

    pub fn set_feature(&self, data: &[u8]) -> bool {
        self.hid.send_feature_report(data).is_ok()
    }

    /// The feature report `id`; `[0]` is the report id.
    pub fn get_feature(&self, id: u8) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; (self.coll.feat_len as usize).max(2)];
        buf[0] = id;
        self.hid.get_feature_report(&mut buf).ok()?;
        Some(buf)
    }

    /// The current input report `id` over the control pipe; `[0]` is the report id.
    pub fn get_input_report(&self, id: u8) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; (self.coll.in_len as usize).max(2)];
        buf[0] = id;
        self.hid.get_input_report(&mut buf).ok()?;
        Some(buf)
    }
}

/// A numbered 2-byte feature report, read with an exact-size buffer.
pub fn feature_byte(c: &Coll, id: u8) -> Option<u8> {
    let mut buf = [id, 0xFF];
    let n = Dev::open(c)?.hid.get_feature_report(&mut buf).ok()?;
    (n == 2 && buf[0] == id).then_some(buf[1])
}

/// A cheap hash of the present HID and USB devices: it changes when something is plugged in or
/// out, including devices without a HID interface.
pub fn fingerprint() -> u64 {
    let names = |dir: &str| fs::read_dir(dir).into_iter().flatten().flatten();
    let mut seen = BTreeSet::new();
    for d in names("/sys/class/hidraw") {
        seen.insert(d.path().canonicalize().unwrap_or_default());
    }
    // A device that comes back to the same port gets a new number.
    for d in names("/sys/bus/usb/devices") {
        let number = fs::read_to_string(d.path().join("devnum")).unwrap_or_default();
        seen.insert(d.path().join(number.trim()));
    }
    let mut h = DefaultHasher::new();
    seen.hash(&mut h);
    h.finish().max(1)
}
