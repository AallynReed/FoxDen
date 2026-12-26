//! VB-Audio's VB-CABLE as FoxDen's virtual microphone: finding it by hardware id, installing and
//! removing it with VB-Audio's own setup, and naming its two endpoints.

use std::path::{Path, PathBuf};

#[cfg(windows)]
mod cable;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
pub use cable::*;
#[cfg(target_os = "linux")]
pub use linux::*;

pub const HARDWARE_ID: &str = "VBAudioVACWDM";
pub const SETUP: &str = "VBCABLE_Setup_x64.exe";
pub const DONATE: &str = "https://vb-audio.com/Cable/";
/// Starts every error from VB-Audio's setup exiting with a failure code.
pub const SETUP_FAILED: &str = "VB-Audio's setup failed";
pub const MIC_NAME: &str = "FoxDen VB-Cable (Microphone)";
pub const FEED_NAME: &str = "FoxDen VB-Cable (Mic feed)";

pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    /// Windows' endpoint id.
    pub id: String,
    /// The name apps and cpal show.
    pub name: String,
    pub capture: bool,
    pub active: bool,
    /// Not the extra 16-channel playback endpoint.
    pub main: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// The driver's device is present.
    pub driver: bool,
    /// FoxDen ran VB-Audio's setup, so FoxDen may remove it.
    pub ours: bool,
    /// The recording endpoint apps pick as a microphone.
    pub mic: Option<Endpoint>,
    /// The playback endpoint FoxDen plays the mic into.
    pub feed: Option<Endpoint>,
    /// FoxDen ran VB-Audio's setup since Windows started, so Windows must restart.
    pub restart: bool,
}

impl Status {
    pub fn ready(&self) -> bool {
        self.mic.as_ref().is_some_and(|e| e.active) && self.feed.as_ref().is_some_and(|e| e.active)
    }

    pub fn renamed(&self) -> bool {
        self.mic.as_ref().is_some_and(|e| e.name == MIC_NAME)
            && self.feed.as_ref().is_some_and(|e| e.name == FEED_NAME)
    }
}

/// Where VB-Audio's files sit: `vbcable` next to the program.
pub fn files_dir(exe_dir: &Path) -> PathBuf {
    exe_dir.join("vbcable")
}
