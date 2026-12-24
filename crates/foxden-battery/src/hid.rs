//! HID access for battery queries.
//!
//! On write and set-feature `data[0]` is the report id (0 when reports are not numbered) and the
//! buffer is padded to the report length; on read a leading 0 report id is stripped, so `buf[0]`
//! is the first payload byte of an unnumbered report.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use linux::list_now;
#[cfg(target_os = "linux")]
pub use linux::{Dev, feature_byte, fingerprint};
#[cfg(windows)]
use win::list_now;
#[cfg(windows)]
pub use win::{Dev, feature_byte, fingerprint};

/// One top-level HID collection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Coll {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    /// USB interface number, -1 when unknown.
    pub iface: i32,
    pub page: u16,
    pub usage: u16,
    pub in_len: u16,
    pub out_len: u16,
    pub feat_len: u16,
    pub product: String,
    pub serial: String,
    pub bluetooth: bool,
}

/// Every HID collection on the system, with its report lengths.
/// Listing opens every collection, so the last list is reused until the device list changes.
pub fn enumerate() -> Vec<Coll> {
    static LAST: std::sync::Mutex<Option<(u64, Vec<Coll>)>> = std::sync::Mutex::new(None);
    let print = fingerprint();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, list)) = last.as_ref()
        && *p == print
        && print != 0
    {
        return list.clone();
    }
    let list = list_now();
    *last = Some((print, list.clone()));
    list
}

/// The collection's path without the part that tells it from others on the same interface.
pub(crate) fn interface_path(path: &str) -> &str {
    path.split_once("&col").map_or(path, |(node, _)| node)
}

impl Dev {
    /// Reads until `pick` accepts a report or the time runs out.
    pub fn read_until<T>(
        &self,
        timeout: Duration,
        mut pick: impl FnMut(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let end = Instant::now() + timeout;
        loop {
            let left = end.checked_duration_since(Instant::now())?;
            if let Some(r) = self.read(left.min(Duration::from_millis(50)))
                && let Some(v) = pick(&r)
            {
                return Some(v);
            }
        }
    }
}
