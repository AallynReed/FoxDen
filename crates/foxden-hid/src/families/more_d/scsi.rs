// SPDX-License-Identifier: GPL-2.0-or-later

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

#[cfg(target_os = "linux")]
pub use linux::{Scsi, enumerate};
#[cfg(windows)]
pub use win::{Scsi, enumerate};

const CDB: usize = 12;

/// A SCSI disk as `scsi_enumerate` lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disk {
    pub path: String,
    /// The same across restarts.
    pub id: String,
    pub vendor: String,
    pub product: String,
}
