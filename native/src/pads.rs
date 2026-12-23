//! Key and knob pads: what FoxDen put on each control, since a pad can't be read back.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use foxden_macropad::{Action, Control, Layout, Media, MouseButton, Wheel};
use foxden_macros::{Hotkey, Input, keys};
use serde::{Deserialize, Serialize};
use tauri::Manager;

use crate::log;
use crate::state::lock;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// The pad sits the other way round, so its last key is shown first.
    #[serde(default)]
    pub turned: bool,
    /// By the pad's own control numbers.
    #[serde(default)]
    pub set: BTreeMap<u8, Action>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub id: String,
    pub layout: Layout,
    pub saved: Saved,
}

impl View {
    /// The controls in the order they are shown.
    pub fn controls(&self) -> Vec<Control> {
        let mut all: Vec<Control> = self.layout.controls().collect();
        if self.saved.turned {
            all[..self.layout.keys as usize].reverse();
        }
        all
    }
}

/// Only the six-key pad's arrangement is known; others are shown four to a row.
pub fn columns(keys: u8) -> u8 {
    if keys == 6 { 3 } else { 4 }
}

pub const MEDIA: [(Media, &str); 6] = [
    (Media::PlayPause, "Play/pause"),
    (Media::Next, "Next track"),
    (Media::Previous, "Previous track"),
    (Media::VolumeUp, "Volume up"),
    (Media::VolumeDown, "Volume down"),
    (Media::Mute, "Mute"),
];

const CLICKS: [(MouseButton, &str); 3] =
    [(MouseButton::Left, "Left click"), (MouseButton::Right, "Right click"), (MouseButton::Middle, "Middle click")];
const WHEELS: [(Wheel, &str); 2] = [(Wheel::Up, "Wheel up"), (Wheel::Down, "Wheel down")];

/// The clicks and wheel turns a pad can do.
pub fn mouse_actions() -> Vec<Action> {
    let wheel = [0, 1, 2, 4].into_iter().flat_map(|mods| WHEELS.map(|(way, _)| Action::Wheel { mods, way }));
    CLICKS.iter().map(|c| Action::Click(c.0)).chain(wheel).collect()
}

/// A caught or typed chord as something a pad can hold.
pub fn from_hotkey(h: Hotkey) -> Result<Action, String> {
    match h.input {
        Input::Key(usage) => {
            let key = u8::try_from(usage).map_err(|_| "That key can't be stored on the pad.")?;
            Ok(Action::Keys { mods: h.mods, keys: vec![key] })
        }
        Input::Button(_) => Err("Mouse clicks are under Mouse.".into()),
    }
}

/// What an action is called, with `tr` for the parts that are words.
pub fn label(a: &Action, tr: impl Fn(&str) -> String) -> String {
    let held = |mods: u8| -> String {
        [(1, "Ctrl+"), (2, "Shift+"), (4, "Alt+"), (8, "Win+")]
            .iter()
            .filter(|(bit, _)| foxden_macros::model::fold(mods) & bit != 0)
            .map(|(_, n)| *n)
            .collect()
    };
    match a {
        Action::Keys { mods, keys: k } => {
            held(*mods) + &k.iter().map(|&u| keys::name(u as u16)).collect::<Vec<_>>().join(" ")
        }
        Action::Media(m) => MEDIA.iter().find(|x| x.0 == *m).map(|x| tr(x.1)).unwrap_or_default(),
        Action::Click(b) => CLICKS.iter().find(|x| x.0 == *b).map(|x| tr(x.1)).unwrap_or_default(),
        Action::Wheel { mods, way } => {
            held(*mods) + &WHEELS.iter().find(|x| x.0 == *way).map(|x| tr(x.1)).unwrap_or_default()
        }
    }
}

/// The pad that is plugged in. Slow: run it off the UI thread.
pub fn scan() -> Option<(String, Layout)> {
    foxden_macropad::find().into_iter().next().map(|p| (p.id, p.layout))
}

pub struct Pads {
    path: PathBuf,
    saved: Mutex<BTreeMap<String, Saved>>,
}

impl Pads {
    pub fn open(path: PathBuf) -> Self {
        let saved = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Pads { path, saved: Mutex::new(saved) }
    }

    fn change(&self, id: &str, f: impl FnOnce(&mut Saved)) -> Result<(), String> {
        let mut all = lock(&self.saved);
        f(all.entry(id.to_string()).or_default());
        let json = serde_json::to_vec_pretty(&*all).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, &self.path)).map_err(|e| {
            log::warn("macros", format!("Couldn't save the key pad's settings: {e}"));
            "FoxDen couldn't save what is on the pad.".to_string()
        })
    }

    pub fn view(&self, id: String, layout: Layout) -> View {
        let saved = lock(&self.saved).get(&id).cloned().unwrap_or_default();
        View { id, layout, saved }
    }

    pub fn turn(&self, id: &str) -> Result<(), String> {
        self.change(id, |s| s.turned = !s.turned)
    }

    pub fn bind(&self, id: &str, control: Control, action: Action) -> Result<(), String> {
        let pads = foxden_macropad::find();
        let pad = pads.iter().find(|p| p.id == id).ok_or("The key pad isn't connected.")?;
        pad.bind(control, &action)?;
        log::info("macros", format!("Put {} on key pad control {:#04x}", label(&action, str::to_string), control.id()));
        self.change(id, |s| {
            s.set.insert(control.id(), action);
        })
    }
}

pub fn start(app: &tauri::AppHandle) {
    app.manage(Pads::open(crate::config::dir().join("key-pads.json")));
}

pub fn get(app: &tauri::AppHandle) -> Option<tauri::State<'static, Pads>> {
    app.try_state::<Pads>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use foxden_macropad::Turn;

    fn english(a: &Action) -> String {
        label(a, str::to_string)
    }

    #[test]
    fn turning_the_pad_reverses_its_keys_only() {
        let mut v = View { id: "key061".into(), layout: Layout { keys: 6, knobs: 1 }, saved: Saved::default() };
        assert_eq!(v.controls()[0], Control::Key(0));
        v.saved.turned = true;
        let c = v.controls();
        assert_eq!((c[0], c[5]), (Control::Key(5), Control::Key(0)));
        assert_eq!(c[6..], [Turn::Left, Turn::Press, Turn::Right].map(|t| Control::Knob(0, t)));
    }

    #[test]
    fn actions_read_like_the_rest_of_the_page() {
        let chord = from_hotkey(Hotkey::parse("Ctrl+Alt+'").unwrap()).unwrap();
        assert_eq!(chord, Action::Keys { mods: 5, keys: vec![0x34] });
        assert_eq!(english(&chord), "Ctrl+Alt+'");
        assert_eq!(english(&Action::Media(Media::PlayPause)), "Play/pause");
        let mouse: Vec<String> = mouse_actions().iter().map(english).collect();
        assert_eq!(mouse.len(), 11);
        assert_eq!((mouse[0].as_str(), mouse[3].as_str(), mouse[6].as_str()), ("Left click", "Wheel up", "Ctrl+Wheel down"));
        assert!(from_hotkey(Hotkey { input: Input::Button(4), mods: 0 }).is_err());
    }

    #[test]
    fn what_was_put_on_a_pad_is_remembered() {
        let dir = std::env::temp_dir().join(format!("foxden-pads-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("key-pads.json");
        let p = Pads::open(path.clone());
        let click = Action::Click(MouseButton::Left);
        p.change("key061", |s| {
            s.set.insert(0xA2, click.clone());
        })
        .unwrap();
        p.turn("key061").unwrap();
        let again = Pads::open(path);
        let saved = lock(&again.saved)["key061"].clone();
        assert!(saved.turned);
        assert_eq!(saved.set[&0xA2], click);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
