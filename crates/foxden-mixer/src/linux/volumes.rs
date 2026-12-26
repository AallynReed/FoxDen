use super::NOT_YET;
use crate::Result;
pub use crate::records::{AppVolume, DeviceVolume};

#[derive(Default)]
pub struct Volumes(());

impl Volumes {
    pub fn read(&mut self, _skip_pid: u32) -> Result<(Vec<AppVolume>, Vec<DeviceVolume>)> {
        Ok(Default::default())
    }

    pub fn set_app(
        &mut self,
        _exe: &str,
        _endpoint: &str,
        _volume: Option<f32>,
        _muted: Option<bool>,
    ) -> Result<()> {
        Err(NOT_YET.into())
    }

    pub fn set_device(&mut self, _id: &str, _volume: Option<f32>, _muted: Option<bool>) -> Result<()> {
        Err(NOT_YET.into())
    }

    pub fn stale(&mut self) {}
}
