// SPDX-License-Identifier: GPL-2.0-or-later

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

#[cfg(target_os = "linux")]
pub use linux::{Port, Serial, board_manufacturer, usb_ports};
#[cfg(windows)]
pub use win::{Serial, board_manufacturer, usb_ports, wide};

/// A COM port of a USB device.
#[cfg(windows)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    pub vid: u16,
    pub pid: u16,
}
