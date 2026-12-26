//! Macros for any keyboard or mouse: the model, plain JSON for scripts, and on Windows playback,
//! hotkeys and recording.

pub mod inputs;
pub mod keys;
pub mod model;
pub mod presets;
pub mod spec;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
pub mod win;

#[cfg(target_os = "linux")]
pub use linux::Host;
pub use model::{Entry, Hotkey, Input, Library, Macro, MediaKey, Mode, Step};
#[cfg(windows)]
pub use win::Host;
