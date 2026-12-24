//! Sound, the screen and key presses for effects that follow them. None of them is read yet, so
//! an effect made elsewhere that needs one says why it stands still.

use foxden_core::{AudioFrame, ScreenFrame};

pub struct AudioCapture(());

impl AudioCapture {
    pub fn start() -> Result<Self, String> {
        Err("FoxDen cannot follow sound on Linux yet".into())
    }

    pub fn frame(&self) -> AudioFrame {
        AudioFrame::default()
    }
}

pub struct ScreenCapture(());

impl ScreenCapture {
    pub fn start() -> Result<Self, String> {
        Err("FoxDen cannot follow the screen on Linux yet".into())
    }

    pub fn frame(&self) -> ScreenFrame {
        ScreenFrame::default()
    }
}

pub struct KeyCapture(());

impl KeyCapture {
    pub fn start() -> Result<Self, String> {
        Err("FoxDen cannot follow key presses on Linux yet".into())
    }

    pub fn frame(&self) -> Vec<(u32, f32, u32)> {
        Vec::new()
    }
}
