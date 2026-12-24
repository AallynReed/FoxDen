pub fn usb_parent(path: &str) -> Option<String> {
    let node = path.split('#').next()?.strip_prefix("/dev/")?;
    let node = std::path::Path::new("/sys/class/hidraw").join(node);
    let node = node.canonicalize().ok()?;
    let device = node.ancestors().find(|d| d.join("idVendor").exists())?;
    Some(device.to_string_lossy().into_owned())
}
