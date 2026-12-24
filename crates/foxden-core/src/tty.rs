//! Serial ports of USB devices on Linux, from sysfs.

use std::fs;
use std::path::Path;

/// A serial port of a USB device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// `fixed_name` of its node.
    pub name: String,
    pub vid: u16,
    pub pid: u16,
}

fn id(dir: &Path, name: &str) -> Option<u16> {
    u16::from_str_radix(fs::read_to_string(dir.join(name)).ok()?.trim(), 16).ok()
}

/// The name udev gave a node for the USB port it is on, which stays the same across restarts, or
/// the node itself when udev gave it none.
pub fn fixed_name(node: &str) -> String {
    let mut names: Vec<_> = fs::read_dir("/dev/serial/by-path")
        .into_iter()
        .flatten()
        .flatten()
        .map(|link| link.path())
        .filter(|link| link.canonicalize().is_ok_and(|to| to == Path::new(node)))
        .collect();
    names.sort();
    names
        .first()
        .map_or_else(|| node.into(), |link| link.to_string_lossy().into_owned())
}

pub fn usb_ports() -> Vec<Port> {
    let Ok(all) = fs::read_dir("/sys/class/tty") else {
        return Vec::new();
    };
    let mut ports: Vec<Port> = all
        .flatten()
        .filter_map(|tty| {
            let device = tty.path().join("device").canonicalize().ok()?;
            let usb = device.ancestors().find(|d| d.join("idVendor").exists())?;
            Some(Port {
                name: fixed_name(&format!("/dev/{}", tty.file_name().to_str()?)),
                vid: id(usb, "idVendor")?,
                pid: id(usb, "idProduct")?,
            })
        })
        .collect();
    ports.sort_by(|a, b| a.name.cmp(&b.name));
    ports
}
