//! The battery history window: one device's level over the last day, week or month.

use std::cell::{Cell, RefCell};
use std::fmt::Write;
use std::time::Duration;

use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use tauri::AppHandle;

use super::stage::fmt;
use super::{BatteryPage, BatteryWindow, I18n, Theme, light_theme, tr};
use crate::battery_history::{self as history, GAP, Left, Sample};

const RANGES: [u64; 3] = [86_400, 7 * 86_400, 30 * 86_400];

struct Open {
    win: BatteryWindow,
    _poll: Timer,
    key: String,
    keys: Vec<String>,
}

thread_local! {
    static BATTERY: RefCell<Option<Open>> = const { RefCell::new(None) };
    /// The plot's left, right, top and bottom inside the graph, in pixels.
    static SIZE: Cell<[f32; 4]> = const { Cell::new([0.0; 4]) };
}

#[derive(Debug, Default, PartialEq)]
struct Plot {
    line: String,
    gap: String,
    charge: String,
    dot: Option<(f32, f32)>,
}

/// The readings from `from` to `to` as path commands. A span without readings goes to `gap`,
/// a rise or a charging span to `charge`, the rest to `line`.
fn plot(samples: &[Sample], from: u64, to: u64, [x0, x1, y0, y1]: [f32; 4]) -> Plot {
    let mut out = Plot::default();
    if to <= from || x1 <= x0 || y1 <= y0 {
        return out;
    }
    let x = |t: f64| x0 + ((t - from as f64) / (to - from) as f64) as f32 * (x1 - x0);
    let y = |p: f64| y1 - (p / 100.0) as f32 * (y1 - y0);
    let mut last = 0u8;
    for pair in samples.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if b.0 < from || b.0 == a.0 {
            continue;
        }
        let kind = if b.0 - a.0 > GAP {
            1
        } else if a.2 || b.1 > a.1 {
            2
        } else {
            3
        };
        let (mut at, mut ap) = (a.0 as f64, f64::from(a.1));
        let cut = a.0 < from;
        if cut {
            ap += (f64::from(b.1) - ap) * (from as f64 - at) / (b.0 as f64 - at);
            at = from as f64;
        }
        let path = match kind {
            1 => &mut out.gap,
            2 => &mut out.charge,
            _ => &mut out.line,
        };
        if kind != last || cut {
            let _ = write!(path, "M {:.1} {:.1} ", x(at), y(ap));
        }
        let _ = write!(path, "L {:.1} {:.1} ", x(b.0 as f64), y(f64::from(b.1)));
        last = kind;
    }
    out.dot = samples
        .last()
        .filter(|s| s.0 >= from)
        .map(|s| (x(s.0.min(to) as f64), y(f64::from(s.1))));
    out
}

fn left_text(app: &AppHandle, left: Option<Left>) -> String {
    match left {
        Some(Left::Charging) => tr(app, "Charging"),
        Some(Left::Seconds(s)) if s < 2 * 3600 => fmt(app, "About {0} min", &[&(s / 60).max(1).to_string()]),
        Some(Left::Seconds(s)) if s < 48 * 3600 => fmt(app, "About {0} hours", &[&s.div_ceil(3600).to_string()]),
        Some(Left::Seconds(s)) => fmt(app, "About {0} days", &[&(s / 86_400).to_string()]),
        None => tr(app, "Not enough readings yet"),
    }
}

fn render(app: &AppHandle, o: &mut Open) {
    let g = o.win.global::<BatteryPage>();
    let devices = history::devices();
    if !devices.iter().any(|(k, _)| *k == o.key) {
        o.key = devices.first().map(|(k, _)| k.clone()).unwrap_or_default();
    }
    let names: Vec<SharedString> = devices.iter().map(|(_, n)| n.as_str().into()).collect();
    o.keys = devices.into_iter().map(|(k, _)| k).collect();
    let index = o.keys.iter().position(|k| *k == o.key).unwrap_or(0);
    super::fill(g.get_devices(), names, |m| g.set_devices(m));
    g.set_device(index as i32);

    let samples = history::samples(&o.key);
    let now = history::now();
    let from = now - RANGES[g.get_range().clamp(0, 2) as usize];
    let stats = history::stats(&samples, from);
    let pct = |v: Option<u8>| v.map_or("-".to_string(), |v| format!("{v}%"));
    g.set_latest(pct(stats.map(|s| s.latest)).into());
    g.set_lowest(pct(stats.map(|s| s.lowest)).into());
    g.set_highest(pct(stats.map(|s| s.highest)).into());
    g.set_change(stats.map_or("-".to_string(), |s| format!("{:+}%", s.change)).into());
    let left = if samples.is_empty() { "-".to_string() } else { left_text(app, history::time_left(&samples, now)) };
    g.set_left(left.into());

    let p = plot(&samples, from, now, SIZE.get());
    g.set_line_path(p.line.into());
    g.set_gap_path(p.gap.into());
    g.set_charge_path(p.charge.into());
    g.set_dot_shown(p.dot.is_some());
    if let Some((x, y)) = p.dot {
        g.set_dot_x(x);
        g.set_dot_y(y);
    }
    g.set_empty(stats.is_none());
}

fn redraw(app: &AppHandle) {
    let _ = BATTERY.try_with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut()
            && let Some(o) = slot.as_mut()
        {
            render(app, o);
        }
    });
}

/// Follows a language change while the window is open.
pub fn set_lang(app: &AppHandle, lang: &str) {
    let changed = BATTERY.with_borrow(|slot| {
        slot.as_ref().is_some_and(|o| {
            let i18n = o.win.global::<I18n>();
            let changed = i18n.get_lang() != lang;
            if changed {
                i18n.set_lang(lang.into());
            }
            changed
        })
    });
    if changed {
        redraw(app);
    }
}

/// Opens the window on the device with this battery key, or on the first one.
pub fn open(app: &AppHandle, key: &str) {
    let shown_already = BATTERY.with_borrow_mut(|slot| {
        slot.as_mut().is_some_and(|o| {
            if !key.is_empty() {
                o.key = key.to_string();
            }
            o.win.global::<BatteryPage>().set_armed(false);
            let _ = o.win.show();
            o.win.window().set_minimized(false);
            true
        })
    });
    if shown_already {
        redraw(app);
        return;
    }
    let win = match BatteryWindow::new() {
        Ok(win) => win,
        Err(e) => {
            crate::log::warn("app", format!("the battery window could not open: {e}"));
            return;
        }
    };
    crate::gpu::watch(win.window());
    win.global::<Theme>().set_light(light_theme());
    win.global::<Theme>().set_motion(super::motion());
    let lang = crate::i18n::language(&crate::state::lock(&super::shared(app)).config.settings.language);
    win.global::<I18n>().set_lang(lang.into());
    let a = app.clone();
    win.global::<I18n>().on_tr(move |_, text| tr(&a, &text).into());

    let g = win.global::<BatteryPage>();
    g.set_devices(ModelRc::new(VecModel::<SharedString>::default()));
    let a = app.clone();
    g.on_graph_size(move |x0, x1, y0, y1| {
        SIZE.set([x0, x1, y0, y1]);
        redraw(&a);
    });
    let a = app.clone();
    g.on_pick_device(move |i| {
        BATTERY.with_borrow_mut(|slot| {
            let Some(o) = slot else { return };
            if let Some(key) = o.keys.get(i as usize) {
                o.key = key.clone();
            }
            o.win.global::<BatteryPage>().set_armed(false);
            render(&a, o);
        })
    });
    let a = app.clone();
    g.on_pick_range(move |i| {
        BATTERY.with_borrow_mut(|slot| {
            let Some(o) = slot else { return };
            o.win.global::<BatteryPage>().set_range(i);
            render(&a, o);
        })
    });
    let a = app.clone();
    g.on_clear(move || {
        BATTERY.with_borrow_mut(|slot| {
            let Some(o) = slot else { return };
            history::clear(&o.key);
            render(&a, o);
        })
    });
    win.window().on_close_requested(|| {
        Timer::single_shot(Duration::ZERO, || {
            BATTERY.with_borrow_mut(|slot| slot.take());
        });
        slint::CloseRequestResponse::HideWindow
    });

    let poll = Timer::default();
    let a = app.clone();
    poll.start(TimerMode::Repeated, Duration::from_secs(10), move || redraw(&a));
    win.window().set_size(slint::LogicalSize::new(720.0, 440.0));
    let _ = win.show();
    BATTERY.with_borrow_mut(|slot| {
        *slot = Some(Open {
            win,
            _poll: poll,
            key: key.to_string(),
            keys: Vec::new(),
        })
    });
    redraw(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: [f32; 4] = [0.0, 100.0, 0.0, 100.0];

    #[test]
    fn drain_charge_and_silence_go_to_their_own_lines() {
        let s = [
            Sample(0, 100, false),
            Sample(1000, 90, false),
            Sample(2000, 80, true),
            Sample(3000, 95, false),
            Sample(10_000, 50, false),
        ];
        let p = plot(&s, 0, 10_000, BOX);
        assert_eq!(p.line, "M 0.0 0.0 L 10.0 10.0 L 20.0 20.0 ");
        assert_eq!(p.charge, "M 20.0 20.0 L 30.0 5.0 ");
        assert_eq!(p.gap, "M 30.0 5.0 L 100.0 50.0 ");
        assert_eq!(p.dot, Some((100.0, 50.0)));
    }

    #[test]
    fn a_line_from_before_the_range_starts_at_its_edge() {
        let s = [Sample(0, 100, false), Sample(2000, 80, false)];
        let p = plot(&s, 1000, 2000, BOX);
        assert_eq!(p.line, "M 0.0 10.0 L 100.0 20.0 ");
        assert_eq!(plot(&s, 3000, 4000, BOX), Plot::default());
    }
}
