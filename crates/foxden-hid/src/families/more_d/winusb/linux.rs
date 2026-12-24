// SPDX-License-Identifier: GPL-2.0-or-later
//! A USB interface no kernel driver holds, through usbfs.

use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use super::super::common::Io;
use super::set_report_setup;

const DEVICES: &str = "/sys/bus/usb/devices";
/// How long a bulk transfer waits.
const TIMEOUT_MS: u32 = 1000;
const CONTROL_TIMEOUT_MS: u32 = 5000;

/// `struct usbdevfs_ctrltransfer` of linux/usbdevice_fs.h.
#[repr(C)]
struct Control {
    kind: u8,
    request: u8,
    value: u16,
    index: u16,
    len: u16,
    timeout: u32,
    data: *mut c_void,
}

/// `struct usbdevfs_bulktransfer`.
#[repr(C)]
struct Bulk {
    ep: u32,
    len: u32,
    timeout: u32,
    data: *mut c_void,
}

nix::ioctl_readwrite!(usb_control, b'U', 0, Control);
nix::ioctl_readwrite!(usb_bulk, b'U', 2, Bulk);
nix::ioctl_read!(usb_claim, b'U', 15, u32);
nix::ioctl_read!(usb_clear_halt, b'U', 21, u32);

fn failed(what: &str) -> impl Fn(nix::errno::Errno) -> String {
    move |e| format!("{what} failed: {}", std::io::Error::from(e))
}

fn read(dir: &Path, name: &str) -> Option<String> {
    Some(fs::read_to_string(dir.join(name)).ok()?.trim().to_string())
}

fn hex(dir: &Path, name: &str) -> Option<u16> {
    u16::from_str_radix(&read(dir, name)?, 16).ok()
}

/// The kernel driver holding an interface. usbfs is a program using it, such as this one.
fn driver(interface: &Path) -> Option<String> {
    let link = fs::read_link(interface.join("driver")).ok()?;
    let name = link.file_name()?.to_string_lossy().into_owned();
    (name != "usbfs").then_some(name)
}

/// `/sys/bus/usb/devices/1-4:1.0#vid_0cf2&pid_a100#instance` for the interface called `1-4:1.0`.
/// The instance is the serial, else where the device is plugged in, so it survives a restart.
fn path_of(name: &str) -> Option<String> {
    let (port, _) = name.split_once(':')?;
    let device = Path::new(DEVICES).join(port);
    let instance = read(&device, "serial")
        .filter(|s| !s.is_empty() && !s.contains(['&', '#']))
        .or_else(|| {
            let place = hidapi::place(&device.canonicalize().ok()?);
            Some(format!("usb&{}", place.replace(['/', ':', '#'], ".")))
        })?;
    Some(format!(
        "{DEVICES}/{name}#vid_{:04x}&pid_{:04x}#{instance}",
        hex(&device, "idVendor")?,
        hex(&device, "idProduct")?,
    ))
}

fn interface_of(path: &str) -> PathBuf {
    path.split('#').next().unwrap_or_default().into()
}

fn has_endpoint(interface: &Path, ep: u8) -> bool {
    interface.join(format!("ep_{ep:02x}")).exists()
}

/// One interface of a USB device, with the bulk endpoints a driver talks on.
pub struct WinUsb {
    usb: File,
    interface: PathBuf,
    out_ep: u8,
    in_ep: u8,
}

impl WinUsb {
    /// The first present device with these ids.
    pub fn open(vid: u16, pid: u16, out_ep: u8, in_ep: u8) -> Result<WinUsb, String> {
        let path = WinUsb::paths(vid, pid)
            .into_iter()
            .find(|p| has_endpoint(&interface_of(p), out_ep))
            .ok_or("not present")?;
        WinUsb::at(&path, out_ep, in_ep)
    }

    /// One interface of a device with several.
    pub fn open_interface(
        vid: u16,
        pid: u16,
        interface: u8,
        out_ep: u8,
        in_ep: u8,
    ) -> Result<WinUsb, String> {
        let path = WinUsb::paths(vid, pid)
            .into_iter()
            .find(|p| hex(&interface_of(p), "bInterfaceNumber") == Some(interface.into()))
            .ok_or("not present")?;
        WinUsb::at(&path, out_ep, in_ep)
    }

    /// Every interface of the devices with these ids that no kernel driver holds.
    pub fn paths(vid: u16, pid: u16) -> Vec<String> {
        let ids = format!("#vid_{vid:04x}&pid_{pid:04x}#");
        let mut out: Vec<String> = fs::read_dir(DEVICES)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|d| path_of(d.file_name().to_str()?))
            .filter(|p| p.contains(&ids) && driver(&interface_of(p)).is_none())
            .collect();
        out.sort();
        out
    }

    /// `paths`: an interface is there whether or not a program has it open.
    pub fn bound_paths(vid: u16, pid: u16) -> Vec<String> {
        WinUsb::paths(vid, pid)
    }

    /// Opens one path from `paths`.
    pub fn at(path: &str, out_ep: u8, in_ep: u8) -> Result<WinUsb, String> {
        let interface = interface_of(path);
        let name = interface.file_name().and_then(|n| n.to_str());
        // Another device can be on the same port by now.
        if name.and_then(path_of).as_deref() != Some(path) {
            return Err("not present".into());
        }
        if let Some(driver) = driver(&interface) {
            return Err(format!("held by the {driver} driver"));
        }
        let number = |dir: &Path, name: &str| read(dir, name)?.parse::<u32>().ok();
        let device = interface.canonicalize().map_err(|e| e.to_string())?;
        let device = device.parent().ok_or("not present")?;
        let bus = number(device, "busnum").ok_or("not present")?;
        let address = number(device, "devnum").ok_or("not present")?;
        let usb = OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!("/dev/bus/usb/{bus:03}/{address:03}"))
            .map_err(|e| format!("open failed: {e}"))?;
        let mut claim: u32 = hex(&interface, "bInterfaceNumber")
            .ok_or("not present")?
            .into();
        // SAFETY: the kernel reads one number. Closing the file gives the interface back.
        unsafe { usb_claim(usb.as_raw_fd(), &mut claim) }.map_err(failed("claim"))?;
        Ok(WinUsb {
            usb,
            interface,
            out_ep,
            in_ep,
        })
    }

    /// Whether the interface has this endpoint.
    pub fn has_pipe(&self, ep: u8) -> bool {
        has_endpoint(&self.interface, ep)
    }

    /// Moves `len` bytes at `data`, which must be valid for that, on a bulk or interrupt endpoint.
    unsafe fn bulk(&self, ep: u8, data: *mut u8, len: usize, ms: u32) -> nix::Result<usize> {
        let mut transfer = Bulk {
            ep: ep.into(),
            len: len as u32,
            timeout: ms,
            data: data.cast(),
        };
        // SAFETY: the caller vouches for `data`, and the call is synchronous.
        unsafe { usb_bulk(self.usb.as_raw_fd(), &mut transfer) }.map(|n| n as usize)
    }

    fn read_in(&self, buf: &mut [u8], ms: u32) -> nix::Result<usize> {
        // SAFETY: `buf` is writable for its length.
        unsafe { self.bulk(self.in_ep, buf.as_mut_ptr(), buf.len(), ms) }
    }

    /// Bulk or interrupt read on the IN endpoint; empty when nothing came within `timeout_ms`.
    pub fn read_pipe(&mut self, len: usize, timeout_ms: u32) -> Result<Vec<u8>, String> {
        let mut buf = vec![0u8; len];
        let n = self.read_in(&mut buf, timeout_ms).unwrap_or(0);
        buf.truncate(n);
        Ok(buf)
    }

    pub fn write_pipe(&mut self, data: &[u8]) -> Result<(), String> {
        Io::write(self, data).map(|_| ())
    }

    /// A control transfer with a data stage, OUT or IN by bit 7 of `kind`; returns the bytes moved.
    pub fn control_data(
        &mut self,
        kind: u8,
        request: u8,
        value: u16,
        index: u16,
        data: &mut [u8],
    ) -> Result<usize, String> {
        let mut transfer = Control {
            kind,
            request,
            value,
            index,
            len: data.len() as u16,
            timeout: CONTROL_TIMEOUT_MS,
            data: if data.is_empty() {
                null_mut()
            } else {
                data.as_mut_ptr().cast()
            },
        };
        // SAFETY: `data` outlives the synchronous call and is `len` bytes long.
        unsafe { usb_control(self.usb.as_raw_fd(), &mut transfer) }
            .map(|n| n as usize)
            .map_err(failed("control transfer"))
    }

    /// A HID output report sent over the control pipe to `interface`, report id first.
    pub fn set_report(&mut self, interface: u8, report: &[u8]) -> Result<(), String> {
        let Some(&id) = report.first() else {
            return Err("empty report".into());
        };
        let (kind, request, value, index) = set_report_setup(interface, id);
        self.control_data(kind, request, value, index, &mut report.to_vec())
            .map(|_| ())
    }

    pub fn product(&mut self) -> Option<String> {
        let device = self.interface.canonicalize().ok()?;
        read(device.parent()?, "product")
    }
}

impl Io for WinUsb {
    fn write(&mut self, data: &[u8]) -> Result<usize, String> {
        // SAFETY: on an OUT endpoint the kernel only reads `data`.
        unsafe {
            self.bulk(
                self.out_ep,
                data.as_ptr().cast_mut(),
                data.len(),
                TIMEOUT_MS,
            )
        }
        .map_err(failed("bulk write"))
    }
    fn read(&mut self, buf: &mut [u8], _timeout_ms: i32) -> Result<usize, String> {
        self.read_in(buf, TIMEOUT_MS).map_err(failed("bulk read"))
    }
    fn control(&mut self, kind: u8, request: u8, value: u16, index: u16) -> Result<(), String> {
        self.control_data(kind, request, value, index, &mut [])
            .map(|_| ())
    }
    /// Clears both pipes, as on Windows.
    fn reset(&mut self) -> Result<(), String> {
        for ep in [self.out_ep, self.in_ep] {
            let mut ep: u32 = ep.into();
            // SAFETY: the kernel reads one number.
            let _ = unsafe { usb_clear_halt(self.usb.as_raw_fd(), &mut ep) };
        }
        Ok(())
    }
}
