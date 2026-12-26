//! What the system says about outputs, inputs, apps and their volumes.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    pub id: String,
    /// The same name cpal gives the device.
    pub name: String,
    pub default: bool,
}

/// An endpoint of either flow, in any state but not present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub active: bool,
    /// USB vendor and product id of the device it belongs to.
    pub usb: Option<(u16, u16)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub pid: u32,
    /// Id of the output it plays on.
    pub endpoint: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub exe: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppVolume {
    pub exe: String,
    /// Id of the output it plays on.
    pub endpoint: String,
    pub volume: f32,
    pub muted: bool,
    pub peak: f32,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeviceVolume {
    pub id: String,
    pub name: String,
    pub capture: bool,
    pub default: bool,
    pub volume: f32,
    pub muted: bool,
    pub peak: f32,
}
