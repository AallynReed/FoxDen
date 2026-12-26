//! What the mixer plays and how loud: channel levels, chat mix, EQ and processing.

use std::sync::{Arc, Mutex};

use crate::chain::{Processing, Reduction};
use crate::channel::Channel;
use crate::chatmix;
use crate::dsp::{Band, default_bands};

#[derive(Debug, Clone)]
pub struct MixState {
    pub volume: [f32; 5],
    pub muted: [bool; 5],
    pub master: f32,
    pub master_muted: bool,
    /// -1 all game … 1 all chat.
    pub chat_mix: f32,
    /// Game and chat gains from a headset's ChatMix dial; it replaces `chat_mix` while set.
    pub dial: Option<(f32, f32)>,
    /// Channels that take the game side of the chat mix, by index; chat is the other side.
    pub game_side: [bool; 5],
    pub eq: [Vec<Band>; 5],
    pub eq_enabled: [bool; 5],
    pub(crate) eq_version: u64,
    /// The mic's noise gate threshold as a linear level, when the gate is on.
    pub gate: Option<f32>,
    /// Peak level per channel since the last read, 0..1.
    pub peaks: [f32; 5],
    pub processing: [Processing; 5],
    pub master_processing: Processing,
    pub(crate) proc_version: u64,
    /// Gain of the mic on the mixer's output, 0 when monitoring is off.
    pub monitor: f32,
    /// Per channel since the last read, then master.
    pub reduction: [Reduction; 6],
}

impl Default for MixState {
    fn default() -> Self {
        Self {
            volume: [1.0; 5],
            muted: [false; 5],
            master: 1.0,
            master_muted: false,
            chat_mix: 0.0,
            dial: None,
            game_side: [true, false, false, false, false],
            eq: std::array::from_fn(|_| default_bands()),
            eq_enabled: [false; 5],
            eq_version: 0,
            gate: None,
            peaks: [0.0; 5],
            processing: Default::default(),
            master_processing: Processing::default(),
            proc_version: 0,
            monitor: 0.0,
            reduction: Default::default(),
        }
    }
}

impl MixState {
    pub fn set_volume(&mut self, c: Channel, v: f32) {
        self.volume[c.index()] = v.clamp(0.0, 1.0);
    }

    pub fn set_muted(&mut self, c: Channel, m: bool) {
        self.muted[c.index()] = m;
    }

    pub fn peak(&self, c: Channel) -> f32 {
        self.peaks[c.index()]
    }

    pub fn set_eq(&mut self, c: Channel, enabled: bool, bands: Vec<Band>) {
        self.eq[c.index()] = bands;
        self.eq_enabled[c.index()] = enabled;
        self.eq_version += 1;
    }

    /// `None` is the master.
    pub fn set_processing(&mut self, c: Option<Channel>, p: Processing) {
        match c {
            Some(c) => self.processing[c.index()] = p,
            None => self.master_processing = p,
        }
        self.proc_version += 1;
    }

    #[cfg(any(windows, test))]
    pub(crate) fn gains(&self) -> [f32; 5] {
        let mut out = [0.0; 5];
        for c in Channel::ALL {
            out[c.index()] = self.gain(c);
        }
        out[Channel::ChatCapture.index()] *= self.monitor;
        out
    }

    /// The linear gain one channel gets right now, chat mix included.
    pub fn gain(&self, c: Channel) -> f32 {
        let i = c.index();
        if self.muted[i] {
            return 0.0;
        }
        let (game, chat) = self.dial.unwrap_or_else(|| chatmix::gains(self.chat_mix));
        let mix = match c {
            Channel::ChatRender => chat,
            Channel::ChatCapture => 1.0,
            c if self.game_side[c.index()] => game,
            _ => 1.0,
        };
        let master = if c.is_capture() {
            1.0
        } else if self.master_muted {
            0.0
        } else {
            self.master
        };
        self.volume[i] * mix * master
    }
}

pub type Controls = Arc<Mutex<MixState>>;

/// A device feeding a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRoute {
    pub channel: Channel,
    /// Device name as the device list gives it.
    pub source: String,
    /// The source is an output device: record what plays on it.
    pub source_is_output: bool,
}

#[derive(Debug, Clone, Default)]
pub struct DeviceList {
    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
    pub default_output: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_mix_gains() {
        let mut s = MixState {
            chat_mix: 1.0,
            ..Default::default()
        };
        assert!(s.gain(Channel::Game) < 1e-6);
        assert!((s.gain(Channel::ChatRender) - 1.0).abs() < 1e-6);
        assert_eq!(s.gain(Channel::Media), 1.0);
        s.game_side[Channel::Media.index()] = true;
        assert!(s.gain(Channel::Media) < 1e-6, "media follows the game side");
        s.dial = Some((0.25, 1.0));
        assert!((s.gain(Channel::Media) - 0.25).abs() < 1e-6);
        assert!((s.gain(Channel::Game) - 0.25).abs() < 1e-6);
        s.dial = None;
        s.game_side[Channel::Media.index()] = false;
        s.set_muted(Channel::Media, true);
        assert_eq!(s.gain(Channel::Media), 0.0);
        s.master = 0.5;
        assert!((s.gain(Channel::ChatRender) - 0.5).abs() < 1e-6);
        assert_eq!(s.gain(Channel::ChatCapture), 1.0);
        assert_eq!(
            s.gains()[Channel::ChatCapture.index()],
            0.0,
            "not monitored"
        );
        s.monitor = 0.5;
        assert_eq!(s.gains()[Channel::ChatCapture.index()], 0.5);
    }
}
