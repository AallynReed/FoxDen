//! HID collections from the system's own records, without asking any device for its strings:
//! a device that never answers costs hidapi 5 s per string on every listing.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod win;

#[cfg(target_os = "linux")]
pub use linux::{collections, place, with_serials};
#[cfg(windows)]
pub use win::{collections, with_serials};

use crate::registry::Info;

/// The part of a path that stays the same across restarts.
#[cfg(windows)]
pub fn place(path: &str) -> &str {
    path
}

/// A collection with the methods drivers used on hidapi's `crate::Dev`.
#[derive(Clone, Debug)]
pub struct Dev {
    info: Info,
    path: std::ffi::CString,
}

impl Dev {
    pub fn new(info: Info) -> Dev {
        let path = std::ffi::CString::new(info.path.clone()).unwrap_or_default();
        Dev { info, path }
    }
    pub fn info(&self) -> &Info {
        &self.info
    }
    pub fn vendor_id(&self) -> u16 {
        self.info.vid
    }
    pub fn product_id(&self) -> u16 {
        self.info.pid
    }
    pub fn path(&self) -> &std::ffi::CStr {
        &self.path
    }
    pub fn serial_number(&self) -> Option<&str> {
        Some(&self.info.serial)
    }
    pub fn product_string(&self) -> Option<&str> {
        Some(&self.info.product)
    }
    pub fn manufacturer_string(&self) -> Option<&str> {
        Some("")
    }
    pub fn interface_number(&self) -> i32 {
        self.info.interface
    }
    pub fn usage_page(&self) -> u16 {
        self.info.usage_page
    }
    pub fn usage(&self) -> u16 {
        self.info.usage
    }
    pub fn release_number(&self) -> u16 {
        self.info.release
    }
    pub fn open_device(&self, api: &hidapi::HidApi) -> hidapi::HidResult<hidapi::HidDevice> {
        api.open_path(&self.path)
    }
}
