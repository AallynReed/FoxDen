// SPDX-License-Identifier: GPL-2.0-or-later
//! Access to USB devices that are not HID: through WinUSB, or usbfs on Linux.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

#[cfg(target_os = "linux")]
pub use linux::WinUsb;
#[cfg(windows)]
pub use win::WinUsb;

/// Class SET_REPORT of an output report: request type, request, value and index.
fn set_report_setup(interface: u8, report_id: u8) -> (u8, u8, u16, u16) {
    (
        0x21,
        0x09,
        0x0200 | u16::from(report_id),
        u16::from(interface),
    )
}

/// The instance part of a device path: the USB serial number when the device has a unique one, else
/// something with a `&` in it.
pub fn instance(path: &str) -> &str {
    path.split('#').nth(2).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    // HID 1.11 7.2.2: SET_REPORT, report type 2 (output) in the high byte of wValue.
    #[test]
    fn set_report() {
        assert_eq!(super::set_report_setup(1, 0xE0), (0x21, 0x09, 0x02E0, 1));
    }
}
