//! How a battery's tray icon looks: the user's choices and the drawing.

use std::collections::BTreeMap;

use foxden_battery::Kind;
use serde::{Deserialize, Serialize};

#[cfg(target_os = "linux")]
use crate::linux::text::glyphs;
#[cfg(target_os = "linux")]
pub use crate::linux::desktop::light_panel as light_taskbar;
#[cfg(windows)]
use windows::glyphs;
#[cfg(windows)]
pub use windows::{icon_size, light_taskbar};

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    Number,
    Icon,
    Battery,
    Ring,
}

/// What the battery and the ring hold. Icons are unreadable in the battery, so it shows the number instead.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Inside {
    Number,
    Icon,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Symbol {
    Keyboard,
    Mouse,
    Headphones,
    Headset,
    Gamepad,
    Microphone,
    Phone,
    Battery,
}

/// The symbols to choose from, with their labels.
pub const SYMBOLS: [(Symbol, &str); 8] = [
    (Symbol::Keyboard, "Keyboard"),
    (Symbol::Mouse, "Mouse"),
    (Symbol::Headphones, "Headphones"),
    (Symbol::Headset, "Headset with microphone"),
    (Symbol::Gamepad, "Controller"),
    (Symbol::Microphone, "Microphone"),
    (Symbol::Phone, "Phone"),
    (Symbol::Battery, "Battery"),
];

impl Symbol {
    fn of(kind: Kind) -> Symbol {
        match kind {
            Kind::Keyboard => Symbol::Keyboard,
            Kind::Mouse => Symbol::Mouse,
            Kind::Headset => Symbol::Headset,
            Kind::Gamepad => Symbol::Gamepad,
            Kind::Microphone => Symbol::Microphone,
            Kind::Phone => Symbol::Phone,
            Kind::Other => Symbol::Battery,
        }
    }

    /// Boxes on a 14 by 12 grid, each drawn (true) or cut out over the ones before: left, top, right, bottom, corner.
    fn shape(self) -> &'static [(bool, [f32; 5])] {
        match self {
            Symbol::Keyboard => &[
                (true, [0.0, 1.0, 14.0, 10.0, 1.0]),
                (false, [2.0, 3.0, 3.0, 4.0, 0.0]),
                (false, [4.0, 3.0, 5.0, 4.0, 0.0]),
                (false, [6.0, 3.0, 8.0, 4.0, 0.0]),
                (false, [9.0, 3.0, 10.0, 4.0, 0.0]),
                (false, [11.0, 3.0, 12.0, 4.0, 0.0]),
                (false, [2.0, 5.0, 3.0, 6.0, 0.0]),
                (false, [4.0, 5.0, 5.0, 6.0, 0.0]),
                (false, [6.0, 5.0, 8.0, 6.0, 0.0]),
                (false, [9.0, 5.0, 10.0, 6.0, 0.0]),
                (false, [11.0, 5.0, 12.0, 6.0, 0.0]),
                (false, [3.0, 7.0, 11.0, 8.0, 0.0]),
            ],
            Symbol::Mouse => &[(true, [3.0, 0.0, 11.0, 12.0, 4.0]), (false, [6.0, 2.0, 8.0, 5.0, 0.0])],
            Symbol::Headphones => &[
                (true, [1.0, 0.0, 13.0, 12.0, 6.0]),
                (false, [3.0, 2.0, 11.0, 12.0, 4.0]),
                (false, [0.0, 6.0, 14.0, 12.0, 0.0]),
                (true, [0.0, 6.0, 4.0, 12.0, 1.0]),
                (true, [10.0, 6.0, 14.0, 12.0, 1.0]),
            ],
            Symbol::Headset => &[
                (true, [1.0, 0.0, 13.0, 12.0, 6.0]),
                (false, [3.0, 2.0, 11.0, 12.0, 4.0]),
                (false, [0.0, 5.0, 14.0, 12.0, 0.0]),
                (true, [0.0, 5.0, 4.0, 10.0, 1.0]),
                (true, [10.0, 5.0, 14.0, 10.0, 1.0]),
                (true, [12.0, 9.0, 13.0, 12.0, 0.0]),
                (true, [6.0, 11.0, 13.0, 12.0, 0.0]),
                (true, [5.0, 10.0, 8.0, 12.0, 0.0]),
            ],
            Symbol::Gamepad => &[
                (true, [0.0, 1.0, 14.0, 9.0, 3.0]),
                (true, [0.0, 4.0, 4.0, 11.0, 2.0]),
                (true, [10.0, 4.0, 14.0, 11.0, 2.0]),
                (false, [2.0, 4.0, 5.0, 5.0, 0.0]),
                (false, [3.0, 3.0, 4.0, 6.0, 0.0]),
                (false, [9.0, 5.0, 10.0, 6.0, 0.0]),
                (false, [11.0, 3.0, 12.0, 4.0, 0.0]),
            ],
            Symbol::Microphone => &[
                (true, [2.0, 0.0, 12.0, 9.0, 4.0]),
                (false, [3.0, 0.0, 11.0, 8.0, 3.0]),
                (false, [2.0, 0.0, 12.0, 4.0, 0.0]),
                (true, [5.0, 0.0, 9.0, 7.0, 2.0]),
                (true, [6.0, 9.0, 8.0, 11.0, 0.0]),
                (true, [4.0, 11.0, 10.0, 12.0, 0.0]),
            ],
            Symbol::Phone => &[
                (true, [3.0, 0.0, 11.0, 12.0, 1.0]),
                (false, [4.0, 1.0, 10.0, 9.0, 0.0]),
                (false, [6.0, 10.0, 8.0, 11.0, 0.0]),
            ],
            Symbol::Battery => &[
                (true, [0.0, 2.0, 13.0, 10.0, 0.0]),
                (false, [1.0, 3.0, 12.0, 9.0, 0.0]),
                (true, [2.0, 4.0, 8.0, 8.0, 0.0]),
                (true, [13.0, 4.0, 14.0, 8.0, 0.0]),
            ],
        }
    }
}

/// How far text may be narrowed, in percent of its own width, before it blurs.
const NARROWEST: i32 = 60;

const GRID: (f32, f32) = (14.0, 12.0);

fn in_box(x: f32, y: f32, [l, t, r, b, corner]: [f32; 5]) -> bool {
    if x < l || x > r || y < t || y > b {
        return false;
    }
    let dx = (l + corner - x).max(x - r + corner).max(0.0);
    let dy = (t + corner - y).max(y - b + corner).max(0.0);
    dx.hypot(dy) <= corner || dx == 0.0 || dy == 0.0
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorBy {
    Level,
    Single,
    Device,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weight {
    Regular,
    Bold,
    ExtraBold,
}

pub const SIZE: (u8, u8) = (50, 150);
pub const THICKNESS: (u8, u8) = (50, 250);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BatteryIcon {
    pub style: Style,
    pub inside: Inside,
    /// Percent of the room for the number or icon; above 100 it grows over the battery or the ring.
    pub size: u8,
    pub weight: Weight,
    /// A contrasting edge around the number or icon.
    pub outline: bool,
    /// Percent of the usual thickness of the bar, the ring and the battery's edge.
    pub thickness: u8,
    /// The level bar under a number or an icon.
    pub bar: bool,
    pub charging_mark: bool,
    /// Colours the number or icon like the level.
    pub color_mark: bool,
    pub color_by: ColorBy,
    pub normal: Rgb,
    pub low: Rgb,
    pub critical: Rgb,
    pub charging: Rgb,
    pub single: Rgb,
    /// Colours picked per device, by battery key.
    pub devices: BTreeMap<String, Rgb>,
    /// Symbols picked per device, by battery key; the others follow the device's type.
    pub symbols: BTreeMap<String, Symbol>,
    pub low_at: u8,
    pub critical_at: u8,
}

impl Default for BatteryIcon {
    fn default() -> Self {
        BatteryIcon {
            style: Style::Number,
            inside: Inside::Number,
            size: 100,
            weight: Weight::Bold,
            outline: false,
            thickness: 100,
            bar: true,
            charging_mark: false,
            color_mark: false,
            color_by: ColorBy::Level,
            normal: [0x4C, 0xAF, 0x50],
            low: [0xF5, 0xA6, 0x23],
            critical: [0xE5, 0x39, 0x35],
            charging: [0x3D, 0xA5, 0xF4],
            single: [0x4C, 0xAF, 0x50],
            devices: BTreeMap::new(),
            symbols: BTreeMap::new(),
            low_at: 25,
            critical_at: 10,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Mark {
    Text(String),
    Symbol(Symbol),
    Nothing,
}

/// One icon, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    style: Style,
    mark: Mark,
    level: Option<u8>,
    size: u8,
    weight: Weight,
    outline: bool,
    thickness: u8,
    bar: bool,
    bolt: bool,
    fill: Rgb,
    ink: Rgb,
    mark_ink: Rgb,
}

impl BatteryIcon {
    pub fn device_color(&self, key: &str) -> Rgb {
        self.devices.get(key).copied().unwrap_or(self.normal)
    }

    pub fn has_symbol(&self) -> bool {
        self.style == Style::Icon || (self.style == Style::Ring && self.inside == Inside::Icon)
    }

    /// A plain number or icon already has the whole tray icon at 100.
    pub fn largest(&self) -> u8 {
        if matches!(self.style, Style::Number | Style::Icon) { 100 } else { SIZE.1 }
    }

    pub fn has_number(&self) -> bool {
        self.style == Style::Number || (self.style != Style::Icon && self.inside == Inside::Number)
    }

    pub fn face(&self, key: &str, kind: Kind, text: String, level: Option<u8>, charging: bool, light: bool) -> Face {
        let critical = !charging && level.is_some_and(|p| p <= self.critical_at);
        let fill = match self.color_by {
            ColorBy::Single => self.single,
            ColorBy::Device => self.device_color(key),
            ColorBy::Level if charging => self.charging,
            ColorBy::Level if critical => self.critical,
            ColorBy::Level if level.is_some_and(|p| p <= self.low_at) => self.low,
            ColorBy::Level => self.normal,
        };
        let ink = if light { [0; 3] } else { [255; 3] };
        let tinted = self.color_mark || (critical && self.color_by == ColorBy::Level);
        let mark = if self.has_symbol() {
            Mark::Symbol(self.symbols.get(key).copied().unwrap_or_else(|| Symbol::of(kind)))
        } else if self.style == Style::Number || self.inside != Inside::Nothing || level.is_none() {
            // Without a level there is nothing to fill, so the word always shows.
            Mark::Text(text)
        } else {
            Mark::Nothing
        };
        Face {
            style: self.style,
            mark,
            level,
            size: self.size.clamp(SIZE.0, self.largest()),
            weight: self.weight,
            outline: self.outline,
            thickness: self.thickness.clamp(THICKNESS.0, THICKNESS.1),
            bar: self.bar,
            bolt: charging && self.charging_mark,
            fill,
            ink,
            mark_ink: if tinted { fill } else { ink },
        }
    }
}

fn bounds(mask: &[u8], w: i32) -> Option<(i32, i32, i32, i32)> {
    let mut b: Option<(i32, i32, i32, i32)> = None;
    for (i, &a) in mask.iter().enumerate() {
        if a == 0 {
            continue;
        }
        let (x, y) = (i as i32 % w, i as i32 / w);
        b = Some(match b {
            None => (x, y, x, y),
            Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
        });
    }
    b
}

/// Glyph coverage of the tallest `text` that fits, cropped: mask, width, height. Wide text is narrowed to stay tall.
fn fitted(text: &str, weight: Weight, max_w: i32, max_h: i32) -> Option<(Vec<u8>, i32, i32)> {
    if text.is_empty() {
        return None;
    }
    let (w, h) = (max_w.max(16) * 3, max_h.max(16) * 2);
    for px in (6..=max_h * 2).rev() {
        let (mut mask, average) = glyphs(text, weight, px, 0, w, h);
        let mut narrow = average;
        loop {
            let (x0, y0, x1, y1) = bounds(&mask, w)?;
            let (gw, gh) = (x1 - x0 + 1, y1 - y0 + 1);
            if gh > max_h {
                break;
            }
            if gw <= max_w {
                let mut out = Vec::with_capacity((gw * gh) as usize);
                for y in y0..=y1 {
                    out.extend_from_slice(&mask[(y * w + x0) as usize..=(y * w + x1) as usize]);
                }
                return Some((out, gw, gh));
            }
            narrow -= 1;
            if narrow * 100 < average * NARROWEST {
                break;
            }
            mask = glyphs(text, weight, px, narrow, w, h).0;
        }
    }
    None
}

struct Canvas {
    size: i32,
    px: Vec<u8>,
}

impl Canvas {
    fn new(size: i32) -> Canvas {
        Canvas { size, px: vec![0; (size * size * 4) as usize] }
    }

    /// Lays `c` over what is there, in straight alpha.
    fn put(&mut self, x: i32, y: i32, c: Rgb, a: u8) {
        if x < 0 || y < 0 || x >= self.size || y >= self.size || a == 0 {
            return;
        }
        let i = ((y * self.size + x) * 4) as usize;
        let p = &mut self.px[i..i + 4];
        let (over, under) = (f32::from(a) / 255.0, f32::from(p[3]) / 255.0);
        let alpha = over + under * (1.0 - over);
        for k in 0..3 {
            let v = (f32::from(c[k]) * over + f32::from(p[k]) * under * (1.0 - over)) / alpha;
            p[k] = v.round() as u8;
        }
        p[3] = (alpha * 255.0).round() as u8;
    }

    fn rect(&mut self, x: [i32; 2], y: [i32; 2], c: Rgb, a: u8) {
        for yy in y[0]..y[1] {
            for xx in x[0]..x[1] {
                self.put(xx, yy, c, a);
            }
        }
    }

    /// Fills where `inside` holds, with smooth edges.
    fn shape(&mut self, c: Rgb, a: u8, inside: impl Fn(f32, f32) -> bool) {
        const N: i32 = 5;
        for y in 0..self.size {
            for x in 0..self.size {
                let mut hits = 0;
                for j in 0..N {
                    for i in 0..N {
                        let at = |v: i32, k: i32| v as f32 + (k as f32 + 0.5) / N as f32;
                        hits += i32::from(inside(at(x, i), at(y, j)));
                    }
                }
                self.put(x, y, c, (i32::from(a) * hits / (N * N)) as u8);
            }
        }
    }

    /// `text` centred in a box.
    fn text(&mut self, text: &str, weight: Weight, x: [i32; 2], y: [i32; 2], ink: Rgb) {
        let (w, h) = (x[1] - x[0], y[1] - y[0]);
        let Some((mask, gw, gh)) = fitted(text, weight, w, h) else { return };
        let (ox, oy) = (x[0] + (w - gw) / 2, y[0] + (h - gh) / 2);
        for yy in 0..gh {
            for xx in 0..gw {
                self.put(ox + xx, oy + yy, ink, mask[(yy * gw + xx) as usize]);
            }
        }
    }

    /// `symbol` centred in a box, on whole pixels where the box is about the grid's size.
    fn symbol(&mut self, symbol: Symbol, x: [i32; 2], y: [i32; 2], ink: Rgb) {
        let (w, h) = ((x[1] - x[0]) as f32, (y[1] - y[0]) as f32);
        let fit = (w / GRID.0).min(h / GRID.1);
        let k = if (1.0..1.2).contains(&fit) { 1.0 } else { fit };
        let ox = (x[0] as f32 + (w - GRID.0 * k) / 2.0).floor();
        let oy = (y[0] as f32 + (h - GRID.1 * k) / 2.0).floor();
        let shape = symbol.shape();
        self.shape(ink, 255, |px, py| {
            let (u, v) = ((px - ox) / k, (py - oy) / k);
            shape.iter().rev().find(|(_, b)| in_box(u, v, *b)).is_some_and(|(on, _)| *on)
        });
    }

    /// A lightning bolt filling the box.
    fn bolt(&mut self, x: [f32; 2], y: [f32; 2], c: Rgb) {
        const P: [(f32, f32); 6] = [(0.62, 0.0), (0.0, 0.58), (0.44, 0.58), (0.34, 1.0), (1.0, 0.4), (0.54, 0.4)];
        self.shape(c, 255, |px, py| {
            let (u, v) = ((px - x[0]) / (x[1] - x[0]), (py - y[0]) / (y[1] - y[0]));
            let mut inside = false;
            for i in 0..P.len() {
                let (a, b) = (P[i], P[(i + 1) % P.len()]);
                if (a.1 > v) != (b.1 > v) && u < (b.0 - a.0) * (v - a.1) / (b.1 - a.1) + a.0 {
                    inside = !inside;
                }
            }
            inside
        });
    }
}

/// How much of `span` pixels the level fills; any charge at all shows.
fn filled(level: Option<u8>, span: i32) -> i32 {
    level.map_or(0, |p| {
        let p = i32::from(p.min(100));
        ((p * span + 50) / 100).max(i32::from(p > 0))
    })
}

impl Face {
    /// The icon as straight-alpha RGBA, and its side length.
    pub fn render(&self, size: u32) -> (Vec<u8>, u32) {
        let s = size as i32;
        let mut c = Canvas::new(s);
        match self.style {
            Style::Number | Style::Icon => self.draw_plain(&mut c),
            Style::Battery => self.draw_battery(&mut c),
            Style::Ring => self.draw_ring(&mut c),
        }
        (c.px, size)
    }

    fn thick(&self, usual: i32) -> i32 {
        ((usual * i32::from(self.thickness) + 50) / 100).max(1)
    }

    /// The number or icon in a box, at the chosen size.
    fn draw_mark(&self, c: &mut Canvas, x: [i32; 2], y: [i32; 2], ink: Rgb) {
        let side = c.size;
        let sized = |[from, to]: [i32; 2], least: f32| {
            let (mid, half) = ((from + to) as f32 / 2.0, (to - from) as f32 * f32::from(self.size) / 200.0);
            let half = half.max(least / 2.0);
            [((mid - half).round() as i32).max(0), ((mid + half).round() as i32).min(side)]
        };
        // Below this no letters fit.
        let (x, y) = (sized(x, 10.0), sized(y, 6.0));
        let mut layer = Canvas::new(side);
        match &self.mark {
            Mark::Text(t) => layer.text(t, self.weight, x, y, ink),
            Mark::Symbol(s) => layer.symbol(*s, x, y, ink),
            Mark::Nothing => return,
        }
        let alpha = |x: i32, y: i32| {
            if x < 0 || y < 0 || x >= side || y >= side { 0 } else { layer.px[((y * side + x) * 4 + 3) as usize] }
        };
        let reach = (side / 16).max(1);
        let [r, g, b] = ink.map(u32::from);
        let edge = if r * 299 + g * 587 + b * 114 > 100_000 { [0; 3] } else { [255; 3] };
        for (py, px) in (0..side).flat_map(|y| (0..side).map(move |x| (y, x))) {
            if self.outline {
                let near = (-reach..=reach).flat_map(|j| (-reach..=reach).map(move |i| (i, j)));
                c.put(px, py, edge, near.map(|(i, j)| alpha(px + i, py + j)).max().unwrap_or(0));
            }
            c.put(px, py, ink, alpha(px, py));
        }
    }

    fn draw_plain(&self, c: &mut Canvas) {
        let s = c.size;
        let bar_h = self.thick((s / 8).max(2));
        let text_h = if self.bar { s - bar_h - 1 } else { s };
        let bolt_w = if self.bolt { s * 5 / 16 } else { 0 };
        let right = if self.bolt { s - bolt_w - 1 } else { s };
        self.draw_mark(c, [0, right], [0, text_h], self.mark_ink);
        if self.bolt {
            let h = text_h as f32;
            c.bolt([(s - bolt_w) as f32, s as f32], [h * 0.12, h * 0.88], self.fill);
        }
        if self.bar {
            let fill = filled(self.level, s);
            c.rect([0, fill], [s - bar_h, s], self.fill, 255);
            c.rect([fill, s], [s - bar_h, s], self.ink, 70);
        }
    }

    fn draw_battery(&self, c: &mut Canvas) {
        let s = c.size;
        let line = self.thick((s / 16).max(1));
        let nub = (s / 8).max(2);
        let h = s * 3 / 4;
        let (top, right) = ((s - h) / 2, s - nub);
        let bottom = top + h;
        c.rect([0, right], [top, top + line], self.ink, 255);
        c.rect([0, right], [bottom - line, bottom], self.ink, 255);
        c.rect([0, line], [top + line, bottom - line], self.ink, 255);
        c.rect([right - line, right], [top + line, bottom - line], self.ink, 255);
        c.rect([right, s], [top + h / 3, bottom - h / 3], self.ink, 255);
        let inner = [line, right - line];
        let edge = inner[0] + filled(self.level, inner[1] - inner[0]);
        // Dimmed behind what is inside, unless an outline already keeps that readable.
        let strength = if self.bolt || (self.mark != Mark::Nothing && !self.outline) { 130 } else { 255 };
        c.rect([inner[0], edge], [top + line, bottom - line], self.fill, strength);
        if self.bolt {
            let (w, mid) = (h as f32 * 0.55, right as f32 / 2.0);
            let y = [(top + line) as f32, (bottom - line) as f32];
            c.bolt([mid - w / 2.0, mid + w / 2.0], y, self.ink);
        } else {
            // A gap, so the number does not run into the edge.
            let gap = (s / 16).max(1);
            self.draw_mark(c, [inner[0] + gap, inner[1] - gap], [top + line + gap, bottom - line - gap], self.ink);
        }
    }

    fn draw_ring(&self, c: &mut Canvas) {
        let s = c.size;
        let mid = s as f32 / 2.0;
        let bare = self.mark == Mark::Nothing && !self.bolt;
        let band = self.thick(if bare { s / 5 } else { s / 8 }.max(2)) as f32;
        let on = move |x: f32, y: f32| {
            let r = (x - mid).hypot(y - mid);
            r <= mid && r >= mid - band
        };
        let turn = move |x: f32, y: f32| ((x - mid).atan2(mid - y) / std::f32::consts::TAU).rem_euclid(1.0);
        let part = filled(self.level, 100) as f32 / 100.0;
        c.shape(self.ink, if bare { 120 } else { 70 }, |x, y| on(x, y) && turn(x, y) >= part);
        c.shape(self.fill, 255, |x, y| on(x, y) && turn(x, y) < part);
        let room = s as f32 - 2.0 * band;
        if self.bolt {
            let (w, h) = (room * 0.5, room * 0.84);
            c.bolt([mid - w / 2.0, mid + w / 2.0], [mid - h / 2.0, mid + h / 2.0], self.fill);
        } else {
            let half = (room / 2.0 - 0.5) as i32;
            let half_h = (room * 0.36) as i32;
            let m = s / 2;
            self.draw_mark(c, [m - half, m + half], [m - half_h, m + half_h], self.mark_ink);
        }
    }
}

/// Panels scale the icon to their own size and do not say which that is.
#[cfg(target_os = "linux")]
pub fn icon_size() -> u32 {
    48
}

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Graphics::Gdi::{
        ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DEFAULT_PITCH,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetTextMetricsW, OUT_DEFAULT_PRECIS,
        SelectObject, SetBkMode, SetTextCharacterExtra, SetTextColor, TEXTMETRICW, TRANSPARENT,
        TextOutW,
    };
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SM_CXSMICON};

    use super::Weight;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn light_taskbar() -> bool {
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("SystemUsesLightTheme");
        let mut v = 0u32;
        let mut size = 4u32;
        let ok = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                &mut v as *mut u32 as _,
                &mut size,
            )
        };
        ok == 0 && v == 1
    }

    pub fn icon_size() -> u32 {
        unsafe {
            let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
            let dpi = if tray.is_null() {
                0
            } else {
                GetDpiForWindow(tray)
            };
            let dpi = if dpi == 0 { GetDpiForSystem() } else { dpi };
            GetSystemMetricsForDpi(SM_CXSMICON, dpi).clamp(16, 64) as u32
        }
    }

    /// White-on-black glyph coverage of `text` at `px`, in a `w`×`h` buffer, and the average letter width used.
    /// `narrow` sets that width; 0 is the font's own.
    pub fn glyphs(text: &str, weight: Weight, px: i32, narrow: i32, w: i32, h: i32) -> (Vec<u8>, i32) {
        let mut average = 0;
        let mut out = vec![0u8; (w * h) as usize];
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if bmp.is_null() || bits.is_null() {
                DeleteDC(dc);
                return (out, 0);
            }
            let old = SelectObject(dc, bmp);
            let (face, heavy) = match weight {
                Weight::Regular => ("Segoe UI", 400),
                Weight::Bold => ("Segoe UI", 700),
                Weight::ExtraBold => ("Segoe UI Black", 900),
            };
            let face = wide(face);
            let font = CreateFontW(
                -px,
                narrow,
                0,
                0,
                heavy,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                ANTIALIASED_QUALITY as u32,
                DEFAULT_PITCH as u32,
                face.as_ptr(),
            );
            let old_font = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0x00FF_FFFF);
            SetTextCharacterExtra(dc, if text.chars().count() >= 3 { -1 } else { 0 });
            let t: Vec<u16> = text.encode_utf16().collect();
            let mut metrics: TEXTMETRICW = std::mem::zeroed();
            if GetTextMetricsW(dc, &mut metrics) != 0 {
                average = metrics.tmAveCharWidth;
            }
            TextOutW(dc, 2, 0, t.as_ptr(), t.len() as i32);
            GdiFlush();
            let px = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize);
            for (o, p) in out.iter_mut().zip(px) {
                *o = (*p & 0xFF) as u8;
            }
            SelectObject(dc, old_font);
            DeleteObject(font);
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
        (out, average)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(look: &BatteryIcon, level: u8, charging: bool) -> Face {
        look.face("m", Kind::Mouse, level.to_string(), Some(level), charging, false)
    }

    fn pixel(px: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        px[i..i + 4].try_into().unwrap()
    }

    #[test]
    fn colours_follow_the_level_and_the_marks() {
        let mut look = BatteryIcon::default();
        assert_eq!(at(&look, 26, false).fill, look.normal);
        assert_eq!(at(&look, 25, false).fill, look.low);
        assert_eq!(at(&look, 10, false).fill, look.critical);
        assert_eq!(at(&look, 10, false).mark_ink, look.critical);
        assert_eq!(at(&look, 5, true).fill, look.charging);
        look.low_at = 40;
        assert_eq!(at(&look, 40, false).fill, look.low);
    }

    #[test]
    fn single_and_device_colours_ignore_the_level() {
        let mut look = BatteryIcon { color_by: ColorBy::Single, single: [1, 2, 3], ..Default::default() };
        assert_eq!(at(&look, 5, false).fill, [1, 2, 3]);
        assert_eq!(at(&look, 5, false).mark_ink, [255; 3]);
        look.color_by = ColorBy::Device;
        assert_eq!(at(&look, 5, true).fill, look.normal);
        look.devices.insert("m".into(), [9, 8, 7]);
        assert_eq!(at(&look, 5, true).fill, [9, 8, 7]);
    }

    #[test]
    fn the_word_stays_when_there_is_no_level() {
        let look = BatteryIcon { style: Style::Ring, inside: Inside::Nothing, ..Default::default() };
        assert_eq!(at(&look, 50, false).mark, Mark::Nothing);
        assert_eq!(look.face("m", Kind::Mouse, "?".into(), None, false, false).mark, Mark::Text("?".into()));
    }

    #[test]
    fn symbols_follow_the_device_until_one_is_picked() {
        let mut look = BatteryIcon { style: Style::Icon, ..Default::default() };
        assert_eq!(at(&look, 50, false).mark, Mark::Symbol(Symbol::Mouse));
        look.symbols.insert("m".into(), Symbol::Headphones);
        assert_eq!(at(&look, 50, false).mark, Mark::Symbol(Symbol::Headphones));
        look.style = Style::Ring;
        assert_eq!(at(&look, 50, false).mark, Mark::Text("50".into()));
        look.inside = Inside::Icon;
        assert_eq!(at(&look, 50, false).mark, Mark::Symbol(Symbol::Headphones));
        look.style = Style::Battery;
        assert_eq!(at(&look, 50, false).mark, Mark::Text("50".into()));
    }

    #[test]
    fn every_symbol_draws_its_own_shape() {
        let drawn: Vec<Vec<u8>> = SYMBOLS
            .iter()
            .map(|(s, _)| {
                let mut look = BatteryIcon { style: Style::Icon, ..Default::default() };
                look.symbols.insert("m".into(), *s);
                at(&look, 50, false).render(16).0
            })
            .collect();
        for (i, a) in drawn.iter().enumerate() {
            assert!(drawn[..i].iter().all(|b| a != b), "{:?}", SYMBOLS[i].0);
        }
    }

    #[test]
    fn every_look_draws_at_every_size() {
        for style in [Style::Number, Style::Icon, Style::Battery, Style::Ring] {
            for size in [16, 20, 24, 32, 64] {
                for (inside, bar, mark) in [(Inside::Number, true, true), (Inside::Nothing, false, false), (Inside::Icon, false, true)] {
                    for level in [0, 1, 50, 100] {
                        let look = BatteryIcon { style, inside, bar, charging_mark: mark, ..Default::default() };
                        for charging in [false, true] {
                            let (px, side) = at(&look, level, charging).render(size);
                            assert_eq!((px.len() as u32, side), (size * size * 4, size));
                            assert!(px.chunks(4).any(|p| p[3] > 100), "{style:?} {size} {level}");
                        }
                    }
                }
            }
        }
    }

    fn ink_rows(look: &BatteryIcon, text: &str) -> usize {
        let face = look.face("m", Kind::Mouse, text.into(), Some(50), false, false);
        let mut layer = Canvas::new(16);
        Face { bar: false, style: Style::Number, ..face }.draw_plain(&mut layer);
        layer.px.chunks(16 * 4).filter(|row| row.chunks(4).any(|p| p[3] > 100)).count()
    }

    #[test]
    fn numbers_use_the_height_and_follow_the_size() {
        let full = BatteryIcon::default();
        assert!(ink_rows(&full, "64") >= 13);
        assert!(ink_rows(&full, "100") >= 11);
        let half = BatteryIcon { size: 50, ..full };
        assert!((5..=8).contains(&ink_rows(&half, "64")));
    }

    #[test]
    fn every_size_weight_and_thickness_shows_the_number() {
        for style in [Style::Number, Style::Battery, Style::Ring] {
            for size in [0, 50, 100, 150, 255] {
                for weight in [Weight::Regular, Weight::Bold, Weight::ExtraBold] {
                    for thickness in [0, 50, 100, 250, 255] {
                        let look = BatteryIcon { style, size, weight, thickness, ..Default::default() };
                        let draw = |text: &str| look.face("m", Kind::Mouse, text.into(), Some(50), false, false).render(16).0;
                        for text in ["7", "64", "100", "LOW"] {
                            assert_ne!(draw(text), draw(""), "{style:?} {size} {weight:?} {thickness} {text}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_outline_contrasts_with_the_number() {
        let look = BatteryIcon { outline: true, size: 60, ..Default::default() };
        let dark = |px: &[u8]| px.chunks(4).any(|p| p[..3] == [0; 3] && p[3] > 100);
        assert!(dark(&at(&look, 64, false).render(16).0));
        assert!(!dark(&at(&BatteryIcon { outline: false, ..look }, 64, false).render(16).0));
    }

    #[test]
    fn the_fill_grows_with_the_level() {
        let look = BatteryIcon { style: Style::Battery, inside: Inside::Nothing, ..Default::default() };
        let (px, n) = at(&look, 50, false).render(32);
        let [r, g, b] = look.normal;
        assert_eq!(pixel(&px, n, 5, 16), [r, g, b, 255]);
        assert_eq!(pixel(&px, n, 25, 16)[3], 0);
        let look = BatteryIcon { style: Style::Ring, inside: Inside::Number, ..look };
        let (px, n) = at(&look, 50, false).render(32);
        assert_eq!(pixel(&px, n, 29, 16), [r, g, b, 255]);
        assert_eq!(pixel(&px, n, 2, 16)[3], 70);
    }
}
