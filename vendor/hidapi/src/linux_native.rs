//! This backend reads devices from sysfs and then talks to hidraw directly.
//!
//! hidraw has one node per interface where Windows has one per top-level collection. Here every
//! collection gets a path of its own, and a device opened by it only reads that collection's
//! reports and pads what it sends to the declared length.
//!
//! In `/dev/hidraw3#pci0000:00/0000:00:14.0/usb/4:1.0/1462:7d99&col02` the part after `#` is where
//! the device is plugged in. It stays the same across restarts, unlike the node's number, and
//! `&col02` is there when the node has several collections.

mod ioctl;

use std::{
    cell::{Cell, Ref, RefCell},
    ffi::{CStr, CString},
    fs::{self, OpenOptions},
    os::{
        fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd},
        unix::fs::OpenOptionsExt,
    },
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use nix::{
    errno::Errno,
    poll::{PollFd, PollFlags, PollTimeout, poll},
    sys::stat::{fstat, major, minor},
    unistd::{read, write},
};

use super::{BusType, DeviceInfo, HidDeviceBackendBase, HidError, HidResult, WcharString};
use crate::descriptor::{self, Collection};
use ioctl::{
    hidraw_ioc_get_feature, hidraw_ioc_get_input, hidraw_ioc_grdescsize, hidraw_ioc_set_feature,
    hidraw_ioc_set_output,
};

// Bus values from linux/input.h
const BUS_USB: u16 = 0x03;
const BUS_BLUETOOTH: u16 = 0x05;
const BUS_I2C: u16 = 0x18;
const BUS_SPI: u16 = 0x1C;

const CLASS: &str = "/sys/class/hidraw";
/// Comes before the two hex digits of a collection's place in its node, counted from 1.
const COLLECTION: &str = "&col";
/// Comes before the place a node's device is plugged in.
const PLACE: char = '#';

pub struct HidApiBackend;

impl HidApiBackend {
    pub fn get_hid_device_info_vector(vid: u16, pid: u16) -> HidResult<Vec<DeviceInfo>> {
        let Ok(nodes) = fs::read_dir(CLASS) else {
            return Ok(Vec::new());
        };
        let mut paths: Vec<PathBuf> = nodes.flatten().map(|n| n.path()).collect();
        paths.sort_by_key(|p| (p.as_os_str().len(), p.clone()));
        Ok(paths
            .iter()
            .filter_map(|p| device_infos(p))
            .flatten()
            .filter(|d| vid == 0 || d.vendor_id == vid)
            .filter(|d| pid == 0 || d.product_id == pid)
            .collect())
    }

    pub fn open(vid: u16, pid: u16) -> HidResult<HidDevice> {
        HidDevice::open(vid, pid, None)
    }

    pub fn open_serial(vid: u16, pid: u16, sn: &str) -> HidResult<HidDevice> {
        HidDevice::open(vid, pid, Some(sn))
    }

    pub fn open_path(device_path: &CStr) -> HidResult<HidDevice> {
        HidDevice::open_path(device_path)
    }
}

/// One attribute by name. Others are left alone: reading some makes a driver ask its device.
fn attribute(dir: &Path, name: &str) -> Option<String> {
    let bytes = fs::read(dir.join(name)).ok()?;
    Some(String::from_utf8_lossy(&bytes).trim().to_string())
}

fn hex(dir: &Path, name: &str) -> Option<u16> {
    u16::from_str_radix(&attribute(dir, name)?, 16).ok()
}

/// Every top-level collection of the hidraw node at `node` in sysfs.
fn device_infos(node: &Path) -> Option<Vec<DeviceInfo>> {
    let node = node.canonicalize().ok()?;
    let hid = node.join("device").canonicalize().ok()?;
    let uevent = attribute(&hid, "uevent")?;
    let property = |key: &str| {
        uevent
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .unwrap_or_default()
    };
    let (bus, vendor_id, product_id) = parse_hid_vid_pid(property("HID_ID"))?;
    let parent = hid.parent()?;
    // A receiver's driver adds the devices paired to it below its own. Windows has only the receiver.
    if parent.join("report_descriptor").exists() {
        return None;
    }
    let mut info = DeviceInfo {
        path: CString::default(),
        vendor_id,
        product_id,
        serial_number: WcharString::String(property("HID_UNIQ").into()),
        release_number: 0,
        manufacturer_string: WcharString::String(String::new()),
        product_string: WcharString::String(property("HID_NAME").into()),
        usage_page: 0,
        usage: 0,
        interface_number: -1,
        bus_type: match bus {
            BUS_USB => BusType::Usb,
            BUS_BLUETOOTH => BusType::Bluetooth,
            BUS_I2C => BusType::I2c,
            BUS_SPI => BusType::Spi,
            _ => BusType::Unknown,
        },
    };
    if let (Some(interface), Some(device)) = (hex(parent, "bInterfaceNumber"), parent.parent()) {
        let text = |name| WcharString::String(attribute(device, name).unwrap_or_default());
        info.manufacturer_string = text("manufacturer");
        info.product_string = text("product");
        info.release_number = hex(device, "bcdDevice").unwrap_or(0);
        // Windows only numbers the interfaces of a device that has more than one.
        if hex(device, "bNumInterfaces") != Some(1) {
            info.interface_number = interface.into();
        }
    }
    let name = format!(
        "/dev/{}{PLACE}{}/{vendor_id:04x}:{product_id:04x}",
        node.file_name()?.to_str()?,
        place(parent),
    );
    let descriptor = fs::read(hid.join("report_descriptor")).unwrap_or_default();
    let collections = descriptor::collections(&descriptor);
    if collections.is_empty() {
        info.path = CString::new(name).ok()?;
        return Some(vec![info]);
    }
    let several = collections.len() > 1;
    collections
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let path = if several {
                format!("{name}{COLLECTION}{:02x}", i + 1)
            } else {
                name.clone()
            };
            Some(DeviceInfo {
                path: CString::new(path).ok()?,
                usage_page: c.usage_page,
                usage: c.usage,
                ..info.clone()
            })
        })
        .collect()
}

/// A device's place in sysfs without the USB bus numbers, which depend on start order.
pub fn place(dir: &Path) -> String {
    let parts = dir.strip_prefix("/sys/devices").unwrap_or(dir).iter();
    let mut usb = false;
    let parts: Vec<String> = parts
        .map(|part| {
            let part = part.to_string_lossy();
            if usb {
                return part.split_once('-').map_or(&*part, |(_, port)| port).into();
            }
            usb = part
                .strip_prefix("usb")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if usb { "usb".into() } else { part.into_owned() }
        })
        .collect();
    parts.join("/")
}

/// A path's node with its place, and which of its collections it names, counted from 0.
fn split_path(path: &str) -> (&str, usize) {
    path.split_once(COLLECTION)
        .and_then(|(node, n)| Some((node, usize::from_str_radix(n, 16).ok()?.checked_sub(1)?)))
        .unwrap_or((path, 0))
}

fn node_of(path: &str) -> &str {
    path.split_once(PLACE).map_or(path, |(node, _)| node)
}

/// Every collection on the system.
pub fn devices() -> Vec<DeviceInfo> {
    HidApiBackend::get_hid_device_info_vector(0, 0).unwrap_or_default()
}

/// The reports of the collection a listed path names, without opening the device.
pub fn collection(path: &CStr) -> Option<Collection> {
    let (node, nth) = split_path(path.to_str().ok()?);
    let node = Path::new(CLASS).join(node_of(node).strip_prefix("/dev/")?);
    let descriptor = fs::read(node.join("device/report_descriptor")).ok()?;
    descriptor::collections(&descriptor).into_iter().nth(nth)
}

/// Parse a HID_ID string to find the bus type, the vendor and product id
///
/// These strings would be of the format
///     type vendor   product
///     0003:000005AC:00008242
fn parse_hid_vid_pid(s: &str) -> Option<(u16, u16, u16)> {
    let mut elems = s.split(':').map(|s| u16::from_str_radix(s, 16));
    let devtype = elems.next()?.ok()?;
    let vendor = elems.next()?.ok()?;
    let product = elems.next()?.ok()?;

    Some((devtype, vendor, product))
}

/// Object for accessing the HID device
pub struct HidDevice {
    blocking: Cell<bool>,
    fd: OwnedFd,
    info: RefCell<Option<DeviceInfo>>,
    /// The collection this was opened for, when the descriptor could be read.
    collection: Option<Collection>,
    /// The node carries reports of other collections, told apart by their ids.
    mixed: bool,
    nth: usize,
}

unsafe impl Send for HidDevice {}

// API for the library to call us, or for internal uses
impl HidDevice {
    pub(crate) fn open(vid: u16, pid: u16, sn: Option<&str>) -> HidResult<Self> {
        for device in HidApiBackend::get_hid_device_info_vector(0, 0)?
            .iter()
            .filter(|device| device.vendor_id == vid && device.product_id == pid)
        {
            match (sn, &device.serial_number) {
                (None, _) => return Self::open_path(&device.path),
                (Some(sn), WcharString::String(serial_number)) if sn == serial_number => {
                    return Self::open_path(&device.path);
                }
                _ => continue,
            };
        }

        Err(HidError::HidApiError {
            message: "device not found".into(),
        })
    }

    pub(crate) fn open_path(device_path: &CStr) -> HidResult<HidDevice> {
        // Paths on Linux can be anything but devnode paths are going to be ASCII
        let path = device_path.to_str().map_err(|_| HidError::HidApiError {
            message: "path is not utf-8".into(),
        })?;
        let (full, nth) = split_path(path);
        let path = node_of(full);
        let fd: OwnedFd = match OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_CLOEXEC | libc::O_NONBLOCK)
            .open(path)
        {
            Ok(f) => f.into(),
            Err(e) => {
                return Err(HidError::HidApiError {
                    message: format!("failed to open device with path {path}: {e}"),
                });
            }
        };

        let mut size = 0_i32;
        if let Err(e) = unsafe { hidraw_ioc_grdescsize(fd.as_raw_fd(), &mut size) } {
            return Err(HidError::HidApiError {
                message: format!("ioctl(GRDESCSIZE) error for {path}, not a HIDRAW device?: {e}"),
            });
        }
        // The node's number can belong to another device by now.
        if full != path {
            let now = syspath(&fd).ok().and_then(|p| device_infos(&p));
            let same = now.is_some_and(|all| {
                all.iter()
                    .any(|d| d.path.to_str().is_ok_and(|p| split_path(p).0 == full))
            });
            if !same {
                return Err(Errno::ENODEV.into());
            }
        }
        let all = syspath(&fd)
            .ok()
            .and_then(|p| fs::read(p.join("device/report_descriptor")).ok())
            .map(|d| descriptor::collections(&d))
            .unwrap_or_default();
        Ok(Self {
            blocking: Cell::new(true),
            fd,
            info: RefCell::new(None),
            mixed: all.len() > 1 && all.iter().any(Collection::numbered),
            collection: all.into_iter().nth(nth),
            nth,
        })
    }

    /// `data` with zeros up to the length its report has in the descriptor.
    fn padded(&self, data: &[u8], length: fn(&Collection, u8) -> Option<usize>) -> Vec<u8> {
        let mut data = data.to_vec();
        if let Some(len) = self.collection.as_ref().and_then(|c| length(c, data[0])) {
            data.resize(data.len().max(len), 0);
        }
        data
    }

    fn is_ours(&self, report: &[u8]) -> bool {
        match (&self.collection, report.first()) {
            (Some(c), Some(&id)) if self.mixed => c.has_input(id),
            _ => true,
        }
    }

    /// One report of any collection, empty when none came in time.
    fn read_any(&self, buf: &mut [u8], timeout: PollTimeout) -> HidResult<usize> {
        let mut pollfds = [PollFd::new(self.fd.as_fd(), PollFlags::POLLIN)];
        let res = poll(&mut pollfds, timeout)?;

        if res == 0 {
            return Ok(0);
        }

        let events = pollfds[0]
            .revents()
            .map(|e| e.intersects(PollFlags::POLLERR | PollFlags::POLLHUP | PollFlags::POLLNVAL));

        if events.is_none() || events == Some(true) {
            return Err(Errno::ENODEV.into());
        }

        match read(self.fd.as_fd(), buf) {
            Ok(w) => Ok(w),
            Err(Errno::EAGAIN) | Err(Errno::EINPROGRESS) => Ok(0),
            Err(e) => Err(e.into()),
        }
    }

    fn info(&self) -> HidResult<Ref<'_, DeviceInfo>> {
        if self.info.borrow().is_none() {
            let info = self.get_device_info()?;
            self.info.replace(Some(info));
        }

        let info = self.info.borrow();
        Ok(Ref::map(info, |i: &Option<DeviceInfo>| i.as_ref().unwrap()))
    }
}

impl AsFd for HidDevice {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.fd.as_fd()
    }
}

impl HidDeviceBackendBase for HidDevice {
    fn write(&self, data: &[u8]) -> HidResult<usize> {
        if data.is_empty() {
            return Err(HidError::InvalidZeroSizeData);
        }

        let data = self.padded(data, Collection::output_len_of);
        Ok(write(self.fd.as_fd(), &data)?)
    }

    fn read(&self, buf: &mut [u8]) -> HidResult<usize> {
        // If the caller asked for blocking, -1 makes us wait forever
        let timeout = if self.blocking.get() { -1 } else { 0 };
        self.read_timeout(buf, timeout)
    }

    fn read_timeout(&self, buf: &mut [u8], timeout: i32) -> HidResult<usize> {
        let invalid = |_| HidError::HidApiError {
            message: format!("invalid timeout value {timeout}"),
        };
        if timeout < 0 {
            loop {
                let n = self.read_any(buf, PollTimeout::NONE)?;
                if n == 0 || self.is_ours(&buf[..n]) {
                    return Ok(n);
                }
            }
        }
        let end = Instant::now() + Duration::from_millis(timeout as u64);
        let mut left = timeout;
        loop {
            let n = self.read_any(buf, PollTimeout::try_from(left).map_err(invalid)?)?;
            if n == 0 || self.is_ours(&buf[..n]) {
                return Ok(n);
            }
            left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
        }
    }

    fn send_feature_report(&self, data: &[u8]) -> HidResult<()> {
        if data.is_empty() {
            return Err(HidError::InvalidZeroSizeData);
        }

        let mut d = self.padded(data, Collection::feature_len_of);

        // The ioctl is marked as read-write so we need to mess with the
        // mutability even though nothing should get written
        let res = match unsafe { hidraw_ioc_set_feature(self.fd.as_raw_fd(), &mut d) } {
            Ok(n) => n as usize,
            Err(e) => {
                return Err(HidError::HidApiError {
                    message: format!("ioctl (SFEATURE): {}", std::io::Error::from(e)),
                });
            }
        };

        if res != d.len() {
            return Err(HidError::IncompleteSendError {
                sent: res,
                all: d.len(),
            });
        }

        Ok(())
    }

    fn get_feature_report(&self, buf: &mut [u8]) -> HidResult<usize> {
        let res = match unsafe { hidraw_ioc_get_feature(self.fd.as_raw_fd(), buf) } {
            Ok(n) => n as usize,
            Err(e) => {
                return Err(HidError::HidApiError {
                    message: format!("ioctl (GFEATURE): {}", std::io::Error::from(e)),
                });
            }
        };

        Ok(res)
    }

    fn send_output_report(&self, buf: &[u8]) -> HidResult<()> {
        if buf.is_empty() {
            return Err(HidError::InvalidZeroSizeData);
        }

        let mut d = self.padded(buf, Collection::output_len_of);

        // The ioctl is marked as read-write so we need to mess with the
        // mutability even though nothing should get written
        let res = match unsafe { hidraw_ioc_set_output(self.fd.as_raw_fd(), &mut d) } {
            Ok(n) => n,
            Err(e) => {
                return Err(HidError::HidApiError {
                    message: format!("ioctl (SOUTPUT): {}", std::io::Error::from(e)),
                });
            }
        };

        if res as usize != d.len() {
            return Err(HidError::IncompleteSendError {
                sent: res as usize,
                all: d.len(),
            });
        }

        Ok(())
    }

    fn get_input_report(&self, data: &mut [u8]) -> HidResult<usize> {
        match unsafe { hidraw_ioc_get_input(self.fd.as_raw_fd(), data) } {
            Ok(n) => Ok(n as usize),
            Err(e) => Err(HidError::HidApiError {
                message: format!("ioctl (GINPUT): {}", std::io::Error::from(e)),
            }),
        }
    }

    fn set_blocking_mode(&self, blocking: bool) -> HidResult<()> {
        self.blocking.set(blocking);
        Ok(())
    }

    fn get_manufacturer_string(&self) -> HidResult<Option<String>> {
        let info = self.info()?;
        Ok(info.manufacturer_string().map(str::to_string))
    }

    fn get_product_string(&self) -> HidResult<Option<String>> {
        let info = self.info()?;
        Ok(info.product_string().map(str::to_string))
    }

    fn get_serial_number_string(&self) -> HidResult<Option<String>> {
        let info = self.info()?;
        Ok(info.serial_number().map(str::to_string))
    }

    fn get_device_info(&self) -> HidResult<DeviceInfo> {
        device_infos(&syspath(&self.fd)?)
            .and_then(|all| all.into_iter().nth(self.nth))
            .ok_or_else(|| HidError::HidApiError {
                message: "failed to create device info".into(),
            })
    }

    fn get_report_descriptor(&self, buf: &mut [u8]) -> HidResult<usize> {
        let descriptor = fs::read(syspath(&self.fd)?.join("device/report_descriptor"))?;
        let min_size = buf.len().min(descriptor.len());
        buf[..min_size].copy_from_slice(&descriptor[..min_size]);
        Ok(min_size)
    }
}

/// The sysfs directory of an open node.
fn syspath(fd: &OwnedFd) -> HidResult<PathBuf> {
    let devnum = fstat(fd.as_fd())?.st_rdev;
    Ok(format!("/sys/dev/char/{}:{}", major(devnum), minor(devnum)).into())
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_parse_hid_vid_pid() {
        assert_eq!(None, parse_hid_vid_pid("Hello World"));
        assert_eq!(Some((1, 1, 1)), parse_hid_vid_pid("1:1:1"));
        assert_eq!(Some((0x11, 0x17, 0x18)), parse_hid_vid_pid("11:0017:00018"));
    }

    #[test]
    fn paths_name_a_collection() {
        assert_eq!(split_path("/dev/hidraw3"), ("/dev/hidraw3", 0));
        assert_eq!(split_path("/dev/hidraw12&col0a"), ("/dev/hidraw12", 9));
        assert_eq!(split_path("/dev/hidraw3&col00"), ("/dev/hidraw3&col00", 0));
        assert_eq!(node_of("/dev/hidraw3#pci0000:00/usb/4:1.0"), "/dev/hidraw3");
        assert_eq!(node_of("/dev/hidraw3"), "/dev/hidraw3");
    }

    #[test]
    fn a_place_has_no_bus_number() {
        let at = |bus: u8| {
            place(Path::new(&format!(
                "/sys/devices/pci0000:00/0000:00:14.0/usb{bus}/{bus}-4/{bus}-4.2/{bus}-4.2:1.1"
            )))
        };
        assert_eq!(at(1), "pci0000:00/0000:00:14.0/usb/4/4.2/4.2:1.1");
        assert_eq!(at(1), at(3));
    }
}
