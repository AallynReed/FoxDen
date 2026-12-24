/// The device instance id in a HID or WinUSB path: `\\?\hid#a#b#{guid}` is `HID\A\B`.
fn instance_id(path: &str) -> Option<String> {
    let rest = path
        .strip_prefix(r"\\?\")
        .or_else(|| path.strip_prefix(r"\\.\"))?;
    let (id, _) = rest.rsplit_once('#')?;
    Some(id.replace('#', "\\").to_ascii_uppercase())
}

/// A whole USB device, not one of its interfaces.
fn is_usb_device(id: &str) -> bool {
    id.starts_with("USB\\VID_") && !id.contains("&MI_")
}

pub fn usb_parent(path: &str) -> Option<String> {
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_IDW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CR_SUCCESS,
    };
    let wide: Vec<u16> = instance_id(path)?.encode_utf16().chain(Some(0)).collect();
    let mut node = 0u32;
    // SAFETY: every buffer handed to CfgMgr outlives its call.
    unsafe {
        if CM_Locate_DevNodeW(&mut node, wide.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
            return None;
        }
        for _ in 0..8 {
            let mut buf = [0u16; 256];
            if CM_Get_Device_IDW(node, buf.as_mut_ptr(), buf.len() as u32, 0) != CR_SUCCESS {
                return None;
            }
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let id = String::from_utf16_lossy(&buf[..end]).to_ascii_uppercase();
            if is_usb_device(&id) {
                return Some(id);
            }
            let mut parent = 0u32;
            if CM_Get_Parent(&mut parent, node, 0) != CR_SUCCESS {
                return None;
            }
            node = parent;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_name_their_device_instance() {
        let hid = r"\\?\hid#vid_1b1c&pid_0c2e&mi_00&col01#7&2c5a&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let id = instance_id(hid).unwrap();
        assert_eq!(id, r"HID\VID_1B1C&PID_0C2E&MI_00&COL01\7&2C5A&0&0000");
        assert!(!is_usb_device(&id));
        let usb = instance_id(
            r"\\?\usb#vid_0cf2&pid_a100#6&1&0&2#{a5dcbf10-6530-11d2-901f-00c04fb951ed}",
        );
        assert!(is_usb_device(&usb.unwrap()));
        assert!(!is_usb_device(r"USB\VID_0CF2&PID_A100&MI_01\7&1&0&1"));
        assert_eq!(instance_id("no prefix"), None);
    }
}
