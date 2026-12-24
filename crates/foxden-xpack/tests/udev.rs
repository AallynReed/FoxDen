//! Keeps `packaging/linux/60-foxden.rules` in step with the device tables. Run with
//! `FOXDEN_WRITE_RULES=1` to write it again.
#![cfg(target_os = "linux")]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

type Id = (u16, u16);

const HEAD: &str = "\
# Lets whoever is logged in at this computer use the devices FoxDen drives.
# Written by crates/foxden-xpack/tests/udev.rs from FoxDen's device tables.
ACTION==\"remove\", GOTO=\"foxden_end\"
SUBSYSTEM==\"hidraw\", GOTO=\"foxden_hid\"
SUBSYSTEM==\"tty\", GOTO=\"foxden_tty\"
SUBSYSTEM==\"usb\", ENV{DEVTYPE}==\"usb_device\", GOTO=\"foxden_usb\"
GOTO=\"foxden_end\"
";

/// FoxDen reaches these through their receiver, and lists only that.
const PAIRED: &str = "\
# No access to what the kernel adds for each keyboard or mouse paired to a receiver.
DEVPATH==\"*/????:????:????.????/????:????:????.????/hidraw/*\", GOTO=\"foxden_end\"
";

/// The rules after it are for the first interface alone.
const FIRST_ONLY: &str = "\
ATTRS{bInterfaceNumber}==\"00\", GOTO=\"foxden_first\"
GOTO=\"foxden_typing\"

LABEL=\"foxden_first\"
# These devices are driven on the interface a keyboard types on, or may be.
";

/// Comes after the devices that need it.
const TYPING: &str = "
LABEL=\"foxden_typing\"
# No access to the interface a USB keyboard types on.
ATTRS{bInterfaceClass}==\"03\", ATTRS{bInterfaceProtocol}==\"01\", GOTO=\"foxden_end\"
";

const ALLOW: &str = "TAG+=\"uaccess\"";

/// The JGINYUE board controller, which is on HID and on a serial port.
const JGINYUE: Id = (0x1A86, 0xE30B);

/// Vendors whose every HID product a driver may ask what it is.
fn vendors() -> BTreeSet<u16> {
    let matchers = foxden_hid::matchers();
    foxden_battery::wanted()
        .into_iter()
        .filter(|(_, pid)| pid.is_none())
        .map(|(vid, _)| vid)
        .chain(matchers.iter().filter_map(|m| m.vid))
        .collect()
}

/// Devices on a serial port or on USB itself. The MSI and Logitech ones among them are on HID.
fn others() -> BTreeSet<Id> {
    foxden_hid::other_devices()
        .into_iter()
        .filter(|d| !matches!(d.0, 0x1462 | 0x046D))
        .chain(foxden_xpack::other_devices())
        .map(|d| (d.0, d.1))
        .chain(foxden_battery::serial_ids())
        .chain([JGINYUE])
        .collect()
}

fn hid() -> BTreeSet<Id> {
    foxden_hid::detectors()
        .iter()
        .chain(&foxden_xpack::detectors())
        .map(|d| (d.vid, d.pid))
        .chain(foxden_xpack::fan_devices().iter().map(|d| (d.0, d.1)))
        .chain(foxden_hid::other_devices().iter().map(|d| (d.0, d.1)))
        .chain(others())
        .chain(
            foxden_battery::wanted()
                .into_iter()
                .filter_map(|(vid, pid)| Some((vid, pid?))),
        )
        .chain(foxden_headset::known())
        .chain([(foxden_macropad::VID, foxden_macropad::PID)])
        .collect()
}

/// Keyboards whose battery is read on their first interface: DAREU A84 and three from SEMICO.
const FIRST: [Id; 4] = [
    (0x260D, 0x0022),
    (0x1A2C, 0x8FFF),
    (0x1A2C, 0xA034),
    (0x1A2C, 0xA036),
];

/// Devices driven on their first interface, which is where a keyboard usually types.
fn first() -> BTreeSet<Id> {
    foxden_hid::detectors()
        .iter()
        .chain(&foxden_xpack::detectors())
        .filter(|d| d.interface == Some(0) || (d.usage_page, d.usage) == (Some(1), Some(6)))
        .map(|d| (d.vid, d.pid))
        .chain(FIRST)
        .collect()
}

fn by_vendor(ids: impl IntoIterator<Item = Id>) -> BTreeMap<u16, Vec<u16>> {
    let mut all: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
    for (vid, pid) in ids {
        all.entry(vid).or_default().push(pid);
    }
    all
}

fn hid_rules(out: &mut String, ids: impl IntoIterator<Item = Id>) {
    for (vid, pids) in by_vendor(ids) {
        let names: Vec<String> = pids
            .iter()
            .map(|pid| format!("*:{vid:04X}:{pid:04X}.*"))
            .collect();
        writeln!(out, "KERNELS==\"{}\", {ALLOW}", names.join("|")).unwrap();
    }
}

fn rules() -> String {
    let mut out = HEAD.to_string();
    let whole = vendors();
    out += "\nLABEL=\"foxden_hid\"\n";
    out += PAIRED;
    out += FIRST_ONLY;
    hid_rules(&mut out, first());
    out += TYPING;
    for vid in &whole {
        writeln!(out, "KERNELS==\"*:{vid:04X}:*\", {ALLOW}").unwrap();
    }
    hid_rules(
        &mut out,
        hid().into_iter().filter(|(vid, _)| !whole.contains(vid)),
    );
    for (label, attr) in [("tty", "ATTRS"), ("usb", "ATTR")] {
        write!(out, "GOTO=\"foxden_end\"\n\nLABEL=\"foxden_{label}\"\n").unwrap();
        for (vid, pids) in by_vendor(others()) {
            let pids: Vec<String> = pids.iter().map(|p| format!("{p:04x}")).collect();
            writeln!(
                out,
                "{attr}{{idVendor}}==\"{vid:04x}\", {attr}{{idProduct}}==\"{}\", {ALLOW}",
                pids.join("|")
            )
            .unwrap();
        }
    }
    out += "\nLABEL=\"foxden_end\"\n";
    out
}

#[test]
fn the_rules_cover_every_device() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../packaging/linux/60-foxden.rules"
    );
    let rules = rules();
    if std::env::var_os("FOXDEN_WRITE_RULES").is_some() {
        std::fs::write(path, &rules).unwrap();
    }
    let kept = std::fs::read_to_string(path).unwrap_or_default();
    assert!(
        kept.replace("\r\n", "\n") == rules,
        "run it again with FOXDEN_WRITE_RULES=1"
    );
    // udev drops longer lines.
    assert!(rules.lines().all(|l| l.len() < 16_000));
}
