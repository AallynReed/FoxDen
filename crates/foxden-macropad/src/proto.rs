//! Messages of the 1189:8890 pads whose serial is "key" and three digits, as their own program
//! sends them: one unnumbered 64-byte report per control.

use serde::{Deserialize, Serialize};

pub const REPORT: usize = 64;
pub const KEYS_MAX: usize = 5;

pub type Report = [u8; REPORT];

/// How many keys and knobs a pad has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub keys: u8,
    pub knobs: u8,
}

impl Layout {
    /// From the USB serial: "key061" is 6 keys and 1 knob.
    pub fn from_serial(serial: &str) -> Option<Self> {
        let digits = serial.strip_prefix("key")?;
        if digits.len() != 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let keys = digits[..2].parse().ok()?;
        let knobs = digits[2..].parse().ok()?;
        ((1..=16).contains(&keys) && knobs <= 3).then_some(Layout { keys, knobs })
    }

    pub fn controls(self) -> impl Iterator<Item = Control> {
        let turns = |k| [Turn::Left, Turn::Press, Turn::Right].map(|t| Control::Knob(k, t));
        (0..self.keys).map(Control::Key).chain((0..self.knobs).flat_map(turns))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Turn {
    Left,
    Press,
    Right,
}

/// One thing on the pad an action can be put on. Keys and knobs count from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Control {
    Key(u8),
    Knob(u8, Turn),
}

const KNOBS_AT: u8 = 0xA1;

impl Control {
    /// The number the pad knows it by.
    pub fn id(self) -> u8 {
        match self {
            Control::Key(n) => n + 1,
            Control::Knob(n, turn) => KNOBS_AT + n * 3 + turn as u8,
        }
    }

    fn check(self, layout: Layout) -> Result<(), String> {
        match self {
            Control::Key(n) if n < layout.keys => Ok(()),
            Control::Knob(n, _) if n < layout.knobs => Ok(()),
            Control::Key(n) => Err(format!("The pad has no key {}.", n as u16 + 1)),
            Control::Knob(n, _) => Err(format!("The pad has no knob {}.", n as u16 + 1)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Media {
    VolumeDown,
    VolumeUp,
    Mute,
    Next,
    Previous,
    PlayPause,
}

impl Media {
    fn bit(self) -> u8 {
        match self {
            Media::VolumeDown => 0x01,
            Media::VolumeUp => 0x02,
            Media::Mute => 0x04,
            Media::Next => 0x08,
            Media::Previous => 0x10,
            Media::PlayPause => 0x20,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wheel {
    Up,
    Down,
}

/// `mods` are HID modifier bits, `keys` keyboard page usages.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Keys { mods: u8, keys: Vec<u8> },
    Media(Media),
    Click(MouseButton),
    Wheel { mods: u8, way: Wheel },
}

const MODS: usize = 1;
const BUTTONS: usize = 2;
const KEYS: usize = 3;
const WHEEL: usize = 5;
const KIND: usize = 8;

/// The report that puts `action` on `control`.
pub fn bind(layout: Layout, control: Control, action: &Action) -> Result<Report, String> {
    let mut r = [0; REPORT];
    control.check(layout)?;
    r[0] = control.id();
    match action {
        Action::Keys { mods, keys } => {
            if keys.is_empty() || keys.contains(&0) {
                return Err("Pick at least one key.".into());
            }
            if keys.len() > KEYS_MAX {
                return Err(format!("The pad can store up to {KEYS_MAX} keys on one control."));
            }
            r[MODS] = *mods;
            r[KEYS..KEYS + keys.len()].copy_from_slice(keys);
        }
        Action::Media(m) => {
            r[KIND] = 2;
            r[MODS] = m.bit();
        }
        Action::Click(b) => {
            r[KIND] = 1;
            r[BUTTONS] = match b {
                MouseButton::Left => 1,
                MouseButton::Right => 2,
                MouseButton::Middle => 4,
            };
        }
        Action::Wheel { mods, way } => {
            r[KIND] = 1;
            r[MODS] = *mods;
            r[WHEEL] = match way {
                Wheel::Up => 0x01,
                Wheel::Down => 0xFF,
            };
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAD: Layout = Layout { keys: 6, knobs: 1 };

    fn sent(control: Control, action: Action) -> [u8; 9] {
        let r = bind(PAD, control, &action).unwrap();
        assert!(r[9..].iter().all(|&b| b == 0));
        r[..9].try_into().unwrap()
    }

    #[test]
    fn the_serial_gives_the_layout() {
        assert_eq!(Layout::from_serial("key061"), Some(PAD));
        assert_eq!(Layout::from_serial("key123"), Some(Layout { keys: 12, knobs: 3 }));
        assert_eq!(Layout::from_serial("key040"), Some(Layout { keys: 4, knobs: 0 }));
        for bad in ["", "key", "key61", "key0611", "key001", "key171", "key064", "key06x", "keyé1", "CH552"] {
            assert_eq!(Layout::from_serial(bad), None, "{bad}");
        }
    }

    #[test]
    fn keys_go_after_their_modifiers() {
        assert_eq!(sent(Control::Key(0), Action::Keys { mods: 0, keys: vec![0x68] }), [1, 0, 0, 0x68, 0, 0, 0, 0, 0]);
        let five = Action::Keys { mods: 0x05, keys: vec![4, 5, 6, 7, 8] };
        assert_eq!(sent(Control::Key(5), five), [6, 5, 0, 4, 5, 6, 7, 8, 0]);
    }

    #[test]
    fn knobs_media_and_mouse() {
        let m = |c, m| sent(c, Action::Media(m));
        assert_eq!(m(Control::Knob(0, Turn::Left), Media::VolumeDown), [0xA1, 0x01, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!(m(Control::Knob(0, Turn::Press), Media::PlayPause), [0xA2, 0x20, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!(m(Control::Knob(0, Turn::Right), Media::VolumeUp), [0xA3, 0x02, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!(sent(Control::Key(1), Action::Click(MouseButton::Middle)), [2, 0, 4, 0, 0, 0, 0, 0, 1]);
        let w = Action::Wheel { mods: 0x01, way: Wheel::Down };
        assert_eq!(sent(Control::Key(1), w), [2, 1, 0, 0, 0, 0xFF, 0, 0, 1]);
    }

    #[test]
    fn what_the_pad_doesnt_have_is_refused() {
        let k = |keys: Vec<u8>| Action::Keys { mods: 0, keys };
        assert!(bind(PAD, Control::Key(6), &k(vec![4])).is_err());
        assert!(bind(PAD, Control::Knob(1, Turn::Left), &k(vec![4])).is_err());
        assert!(bind(PAD, Control::Key(0), &k(vec![])).is_err());
        assert!(bind(PAD, Control::Key(0), &k(vec![4; 6])).is_err());
    }
}
