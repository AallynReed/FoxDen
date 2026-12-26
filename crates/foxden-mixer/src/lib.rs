//! FoxDen's audio mixer: channels with volume, mute, chat mix and EQ, fed by devices and by
//! single apps captured with Windows' process loopback.

pub mod analysis;
#[cfg(windows)]
pub mod capture;
pub mod chain;
pub mod channel;
pub mod chatmix;
pub mod denoise;
pub mod dsp;
pub mod dynamics;
pub mod park;
pub mod presets;
mod mix;
mod records;
#[cfg(windows)]
pub mod router;
#[cfg(windows)]
pub mod system;
pub mod tune;
#[cfg(windows)]
pub mod volumes;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{router, system, volumes};

pub use channel::Channel;

pub type Result<T> = std::result::Result<T, String>;
