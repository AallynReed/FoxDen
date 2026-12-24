//! Fallback for any vendor: the levels the kernel keeps for wireless mice, keyboards and controllers.

use std::fs;
use std::path::Path;

use crate::util::{guess_kind, kind_from_collections};
use crate::{Battery, Ctx, Kind};

const POWER: &str = "/sys/class/power_supply";
const BUS_BLUETOOTH: u16 = 5;

/// Bus, vendor and product from a uevent's `HID_ID=0005:0000045E:00000B13`.
fn hid_id(uevent: &str) -> Option<(u16, u16, u16)> {
    let mut parts = uevent
        .lines()
        .find_map(|l| l.strip_prefix("HID_ID="))?
        .split(':')
        .map(|p| u16::from_str_radix(p.trim(), 16).ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// A percentage for the levels of devices that only report one in words.
fn coarse(level: &str) -> Option<u8> {
    match level {
        "Critical" => Some(5),
        "Low" => Some(25),
        "Normal" => Some(60),
        "High" => Some(80),
        "Full" => Some(100),
        _ => None,
    }
}

fn read(dir: &Path, name: &str) -> Option<String> {
    let text = fs::read_to_string(dir.join(name)).ok()?;
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn poll_power_supply(ctx: &mut Ctx) {
    let Ok(all) = fs::read_dir(POWER) else { return };
    let mut dirs: Vec<_> = all.flatten().map(|d| d.path()).collect();
    dirs.sort();
    for dir in dirs {
        // The laptop's own battery has no device scope.
        if read(&dir, "scope").as_deref() != Some("Device") {
            continue;
        }
        // The device, then the receiver it is paired to.
        let device = dir.join("device").canonicalize().unwrap_or_default();
        let ids: Vec<_> = device
            .ancestors()
            .filter_map(|d| hid_id(&read(d, "uevent")?))
            .collect();
        if ids.iter().any(|&(_, vid, pid)| ctx.is_claimed(vid, pid)) {
            continue;
        }
        let (bus, vid, pid) = ids.first().copied().unwrap_or_default();
        let words = read(&dir, "capacity_level").unwrap_or_default();
        let exact = read(&dir, "capacity").and_then(|c| c.parse().ok());
        let Some(percent) = exact.filter(|&p| p <= 100).or_else(|| coarse(&words)) else {
            continue;
        };
        let name = read(&dir, "model_name").unwrap_or_else(|| "Wireless device".into());
        let mut kind = kind_from_collections(&ctx.colls, vid, pid);
        if kind == Kind::Other {
            kind = guess_kind(&name);
        }
        let b = Battery {
            key: ctx.stable_key(&format!("hid-{vid:04x}:{pid:04x}")),
            name,
            via: if bus == BUS_BLUETOOTH {
                "Bluetooth"
            } else {
                "USB"
            }
            .into(),
            kind,
            percent: Some(percent),
            level: if exact.is_none() {
                words
            } else {
                String::new()
            },
            charging: read(&dir, "status").as_deref() == Some("Charging"),
            ..Default::default()
        };
        if ids.is_empty() {
            ctx.out.push(b);
        } else {
            ctx.add(b, vid, pid);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_come_from_the_uevent() {
        let u =
            "DRIVER=microsoft\nHID_ID=0005:0000045E:00000B13\nHID_NAME=Xbox Wireless Controller\n";
        assert_eq!(hid_id(u), Some((5, 0x045E, 0x0B13)));
        assert_eq!(hid_id("HID_NAME=x"), None);
    }
}
