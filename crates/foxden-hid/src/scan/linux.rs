//! HID collections from sysfs, which already holds every string.

use hidapi::BusType;

use crate::registry::{Bus, Info};

/// Every HID collection the kernel lists now.
pub fn collections() -> Vec<Info> {
    hidapi::devices()
        .iter()
        .map(|d| Info {
            vid: d.vendor_id(),
            pid: d.product_id(),
            interface: d.interface_number(),
            usage_page: d.usage_page(),
            usage: d.usage(),
            path: d.path().to_string_lossy().into_owned(),
            serial: d.serial_number().unwrap_or_default().trim().into(),
            product: d.product_string().unwrap_or_default().trim().into(),
            bus: match d.bus_type() {
                BusType::Usb => Bus::Usb,
                BusType::Bluetooth => Bus::Bluetooth,
                _ => Bus::Other,
            },
            release: d.release_number(),
        })
        .collect()
}

/// `collections`, which has the serial numbers already.
pub fn with_serials(_wait: std::time::Duration) -> Vec<Info> {
    collections()
}

/// The part of a path that stays the same across restarts.
pub fn place(path: &str) -> &str {
    path.split_once('#').map_or(path, |(_, place)| place)
}
