//! The Macros page's key pad: pick a control, choose what it does, save it to the pad.

use std::cell::RefCell;

use foxden_macropad::{Action, Control, Turn};
use foxden_macros::Hotkey;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use tauri::AppHandle;

use super::{AppWindow, MacrosPage, PadCell, fill, macros, tr, with_win};
use crate::pads::{self, MEDIA, View};

const KEYS: i32 = 0;
const MEDIA_KEYS: i32 = 1;
const MOUSE: i32 = 2;

#[derive(Default)]
struct Ui {
    pad: Option<View>,
    sel: usize,
    kind: i32,
    draft: Option<Action>,
    busy: bool,
    scanning: bool,
    ticks: u8,
}

impl Ui {
    fn control(&self) -> Option<Control> {
        self.pad.as_ref()?.controls().get(self.sel).copied()
    }

    fn saved(&self) -> Option<&Action> {
        self.pad.as_ref()?.saved.set.get(&self.control()?.id())
    }

    fn undo(&mut self) {
        self.draft = None;
        self.kind = self.saved().map_or(KEYS, kind);
    }
}

thread_local! {
    static UI: RefCell<Ui> = RefCell::new(Ui::default());
}

fn kind(a: &Action) -> i32 {
    match a {
        Action::Keys { .. } => KEYS,
        Action::Media(_) => MEDIA_KEYS,
        Action::Click(_) | Action::Wheel { .. } => MOUSE,
    }
}

/// The action's place in its list, or -1.
fn at(a: &Action) -> i32 {
    let i = match a {
        Action::Keys { .. } => None,
        Action::Media(m) => MEDIA.iter().position(|x| x.0 == *m),
        Action::Click(_) | Action::Wheel { .. } => pads::mouse_actions().iter().position(|x| x == a),
    };
    i.map_or(-1, |i| i as i32)
}

fn name(app: &AppHandle, v: &View, i: usize, c: Control) -> String {
    match c {
        Control::Key(_) => format!("{} {}", tr(app, "Key"), i + 1),
        Control::Knob(n, turn) => {
            let turn = match turn {
                Turn::Left => tr(app, "Turn left"),
                Turn::Press => tr(app, "Press down"),
                Turn::Right => tr(app, "Turn right"),
            };
            if v.layout.knobs > 1 { format!("{}: {turn}", n + 1) } else { turn }
        }
    }
}

fn draw(app: &AppHandle) {
    with_win(|w| {
        let g = w.global::<MacrosPage>();
        UI.with_borrow(|u| {
            let Some(v) = &u.pad else {
                g.set_pad_name("".into());
                g.set_pad_open(false);
                return;
            };
            let say = |a: &Action| pads::label(a, |t| tr(app, t));
            let cells: Vec<PadCell> = v
                .controls()
                .into_iter()
                .enumerate()
                .map(|(i, c)| PadCell {
                    name: name(app, v, i, c).into(),
                    action: v.saved.set.get(&c.id()).map(say).unwrap_or_default().into(),
                })
                .collect();
            g.set_pad_control(cells.get(u.sel).map(|c| c.name.clone()).unwrap_or_default());
            let (keys, knobs) = cells.split_at(v.layout.keys as usize);
            fill(g.get_pad_keys(), keys.to_vec(), |x| g.set_pad_keys(x));
            fill(g.get_pad_knobs(), knobs.to_vec(), |x| g.set_pad_knobs(x));
            g.set_pad_columns(pads::columns(v.layout.keys) as i32);
            g.set_pad_name(tr(app, &format!("Keys: {}, knobs: {}", v.layout.keys, v.layout.knobs)).into());
            g.set_pad_sel(u.sel as i32);
            g.set_pad_kind(u.kind);
            let shown = u.draft.as_ref().or(u.saved()).filter(|a| kind(a) == u.kind);
            g.set_pad_chord(shown.filter(|a| kind(a) == KEYS).map(say).unwrap_or_default().into());
            g.set_pad_pick(shown.map_or(-1, at));
            g.set_pad_changed(u.draft.is_some() && u.draft.as_ref() != u.saved());
            g.set_pad_busy(u.busy);
        });
    });
}

fn say(app: &AppHandle, status: &str, problem: &str) {
    with_win(|w| {
        let g = w.global::<MacrosPage>();
        g.set_pad_status(tr(app, status).into());
        g.set_pad_problem(tr(app, problem).into());
    });
}

fn show(app: &AppHandle, found: Option<(String, foxden_macropad::Layout)>) {
    let Some(store) = pads::get(app) else { return };
    let next = found.map(|(id, layout)| store.view(id, layout));
    let changed = UI.with_borrow_mut(|u| {
        if u.pad == next {
            return false;
        }
        let same = u.pad.as_ref().map(|p| (&p.id, p.layout)) == next.as_ref().map(|p| (&p.id, p.layout));
        u.pad = next;
        if !same {
            u.sel = 0;
            u.undo();
        }
        true
    });
    if changed {
        draw(app);
    }
}

/// Looks for a pad on another thread.
pub fn scan(app: &AppHandle) {
    if UI.with_borrow_mut(|u| std::mem::replace(&mut u.scanning, true)) {
        return;
    }
    let a = app.clone();
    std::thread::spawn(move || {
        let found = pads::scan();
        let _ = slint::invoke_from_event_loop(move || {
            UI.with_borrow_mut(|u| u.scanning = false);
            show(&a, found);
        });
    });
}

/// Every half second while the page is open.
pub fn tick(app: &AppHandle) {
    let due = UI.with_borrow_mut(|u| {
        u.ticks = (u.ticks + 1) % 4;
        u.ticks == 0
    });
    if due {
        scan(app);
    }
}

fn draft(app: &AppHandle, a: Result<Action, String>) {
    match a {
        Ok(a) => {
            UI.with_borrow_mut(|u| {
                u.kind = kind(&a);
                u.draft = Some(a);
            });
            say(app, "", "");
        }
        Err(e) => say(app, "", &e),
    }
    draw(app);
}

pub fn caught(app: &AppHandle, h: Hotkey) {
    draft(app, pads::from_hotkey(h));
}

fn save(app: &AppHandle) {
    let Some(store) = pads::get(app) else { return };
    let job = UI.with_borrow_mut(|u| {
        if u.busy {
            return None;
        }
        let job = (u.pad.as_ref()?.id.clone(), u.control()?, u.draft.clone()?);
        u.busy = true;
        Some(job)
    });
    let Some((id, control, action)) = job else { return };
    say(app, "", "");
    draw(app);
    let a = app.clone();
    std::thread::spawn(move || {
        let r = store.bind(&id, control, action.clone());
        let found = pads::scan();
        let _ = slint::invoke_from_event_loop(move || {
            UI.with_borrow_mut(|u| {
                u.busy = false;
                if r.is_ok() && u.control() == Some(control) && u.draft.as_ref() == Some(&action) {
                    u.draft = None;
                }
            });
            show(&a, found);
            match r {
                Ok(()) => say(&a, "Sent to the pad. Press it to check.", ""),
                Err(e) => say(&a, "", &e),
            }
            draw(&a);
        });
    });
}

pub fn bind(w: &AppWindow, app: &AppHandle) {
    let g = w.global::<MacrosPage>();
    let list = |x: Vec<String>| ModelRc::new(VecModel::from(x.into_iter().map(SharedString::from).collect::<Vec<_>>()));
    g.set_pad_media(list(MEDIA.iter().map(|m| tr(app, m.1)).collect()));
    g.set_pad_mouse(list(pads::mouse_actions().iter().map(|a| pads::label(a, |t| tr(app, t))).collect()));

    let a = app.clone();
    g.on_pad_select(move |i| {
        if let Some(m) = macros::store(&a) {
            m.cancel_catch();
        }
        UI.with_borrow_mut(|u| {
            u.sel = i.max(0) as usize;
            u.undo();
        });
        say(&a, "", "");
        draw(&a);
    });
    let a = app.clone();
    g.on_pad_turn(move || {
        let Some(store) = pads::get(&a) else { return };
        let Some((id, layout)) = UI.with_borrow(|u| u.pad.as_ref().map(|p| (p.id.clone(), p.layout))) else { return };
        let r = store.turn(&id);
        // The same control stays chosen, at its new place.
        UI.with_borrow_mut(|u| {
            let keys = layout.keys as usize;
            if u.sel < keys {
                u.sel = keys - 1 - u.sel;
            }
        });
        show(&a, Some((id, layout)));
        say(&a, "", &r.err().unwrap_or_default());
    });
    let a = app.clone();
    g.on_set_pad_kind(move |k| {
        UI.with_borrow_mut(|u| {
            u.kind = k;
            u.draft = None;
        });
        draw(&a);
    });
    let a = app.clone();
    g.on_set_pad_pick(move |i| {
        let i = i.max(0) as usize;
        let picked = match UI.with_borrow(|u| u.kind) {
            MEDIA_KEYS => MEDIA.get(i).map(|m| Action::Media(m.0)),
            MOUSE => pads::mouse_actions().get(i).cloned(),
            _ => None,
        };
        if let Some(p) = picked {
            draft(&a, Ok(p));
        }
    });
    let a = app.clone();
    g.on_pad_catch(move || macros::catch(&a, "pad"));
    let a = app.clone();
    g.on_pad_type(move |t| draft(&a, Hotkey::parse(&t).and_then(pads::from_hotkey)));
    let a = app.clone();
    g.on_pad_undo(move || {
        UI.with_borrow_mut(Ui::undo);
        say(&a, "", "");
        draw(&a);
    });
    let a = app.clone();
    g.on_pad_save(move || save(&a));
}
