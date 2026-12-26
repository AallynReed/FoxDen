use super::NOT_YET;
use crate::Result;
use crate::channel::Channel;
pub use crate::mix::{Controls, DeviceList, DeviceRoute, MixState};

pub fn list_devices() -> Result<DeviceList> {
    Ok(DeviceList::default())
}

pub struct Router(());

impl Router {
    pub fn start(_output: &str, _routes: &[DeviceRoute], _controls: Controls) -> Result<Router> {
        Err(NOT_YET.into())
    }

    pub fn set_apps(&mut self, _wanted: &[(Channel, u32)]) {}

    pub fn app_errors(&self) -> Vec<(u32, String)> {
        Vec::new()
    }
}

pub struct VirtualMic(());

impl VirtualMic {
    pub fn start(_source: &str, _source_is_output: bool, _feed: &str, _controls: Controls) -> Result<Self> {
        Err(NOT_YET.into())
    }
}

pub fn record(_name: &str, _loopback: bool, _secs: f32) -> Result<(Vec<f32>, u32)> {
    Err(NOT_YET.into())
}
