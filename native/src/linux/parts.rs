//! The motherboard and graphics cards as the kernel lists them. Memory modules need root.

use std::fs;
use std::path::Path;

const NAMES: [&str; 2] = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"];

fn read(path: impl AsRef<Path>) -> Option<String> {
    Some(fs::read_to_string(path).ok()?.trim().to_string())
}

/// The board's maker and model.
pub fn board() -> Option<(String, String)> {
    Some((read("/sys/class/dmi/id/board_vendor")?, read("/sys/class/dmi/id/board_name")?))
}

/// Each graphics card's name, and its ids written the way Windows does.
pub fn cards() -> Vec<(String, String)> {
    let Ok(slots) = fs::read_dir("/sys/bus/pci/devices") else {
        return Vec::new();
    };
    let names = NAMES.iter().find_map(read).unwrap_or_default();
    slots
        .flatten()
        .filter_map(|slot| {
            let id = |file: &str| u32::from_str_radix(read(slot.path().join(file))?.trim_start_matches("0x"), 16).ok();
            // Class 3 is a display.
            if id("class")? >> 16 != 3 {
                return None;
            }
            let (vendor, device) = (id("vendor")?, id("device")?);
            let (maker, model) = (id("subsystem_vendor")?, id("subsystem_device")?);
            Some((
                card_name(&names, vendor, device)?,
                format!("VEN_{vendor:04X}&DEV_{device:04X}&SUBSYS_{model:04X}{maker:04X}"),
            ))
        })
        .collect()
}

/// The name shops use, which the list gives in brackets after the chip's own.
fn card_name(names: &str, vendor: u32, device: u32) -> Option<String> {
    let brand = match vendor {
        0x10DE => "NVIDIA",
        0x1002 => "AMD",
        _ => return None,
    };
    let (vendor, device) = (format!("{vendor:04x}  "), format!("\t{device:04x}  "));
    let name = names
        .lines()
        .skip_while(|line| !line.starts_with(&vendor))
        .skip(1)
        .take_while(|line| line.starts_with(['\t', '#']))
        .find_map(|line| line.strip_prefix(&device))?;
    let (_, name) = name.rsplit_once('[')?;
    Some(format!("{brand} {}", name.trim_end_matches(']')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_are_named_like_the_box_they_came_in() {
        let names = "# comment\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t7550  Navi 48 [Radeon RX 9070/9070 XT]\n\
            \t\t1043 061a  TUF\n\t9999  Bare chip\n10de  NVIDIA Corporation\n\t2684  AD102 [GeForce RTX 4090]\n\
            10df  Emulex\n\t7550  Something [Else]\n";
        assert_eq!(card_name(names, 0x1002, 0x7550).as_deref(), Some("AMD Radeon RX 9070/9070 XT"));
        assert_eq!(card_name(names, 0x10DE, 0x2684).as_deref(), Some("NVIDIA GeForce RTX 4090"));
        assert_eq!(card_name(names, 0x10DE, 0x7550), None);
        assert_eq!(card_name(names, 0x1002, 0x9999), None);
        assert_eq!(card_name(names, 0x8086, 0x7550), None);
    }
}
