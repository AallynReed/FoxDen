use crate::effect::{Text, along, band, color, hash, range, smooth, toggle};
use crate::{
    Batteries, Color, Control, Device, DeviceKind, Effect, Inputs, KeyTable, ParamInfo, Pass, Press,
    Scratch, battery_low, key_at,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// How a layer meets what is under it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Blend {
    #[default]
    #[serde(alias = "over")]
    Normal,
    Add,
    Screen,
    Multiply,
    /// Recolours what is under it, keeping its brightness.
    Tint,
    Overlay,
    Lighten,
    Darken,
    Difference,
    SoftLight,
}

/// Where a layer's colour comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colors {
    #[default]
    Single,
    /// From the colour to the second colour as it fades.
    FadeToSecond,
    /// Each press its own hue, in turn.
    Rainbow,
    Random,
    /// Hue by place on the canvas, left to right.
    ByPosition,
}

/// How a light dies away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    Linear,
    #[default]
    Smooth,
    Quick,
    Slow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lines {
    #[default]
    Both,
    Row,
    Column,
}

/// Which half or quarter of the canvas a mirror copies onto the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MirrorMode {
    #[default]
    LeftToRight,
    RightToLeft,
    TopToBottom,
    BottomToTop,
    /// The top left quarter onto the other three.
    Quad,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlipAxis {
    #[default]
    Horizontal,
    Vertical,
    Both,
}

/// What a vignette darkens toward the edges of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extent {
    #[default]
    Device,
    Canvas,
}

/// Whether each LED flickers on its own or all together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlickerPer {
    #[default]
    #[serde(rename = "each_light", alias = "led")]
    Led,
    Canvas,
}

/// What of the colour below picks the place on a remap's gradient.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemapBy {
    #[default]
    Brightness,
    Hue,
}

/// An effect drawn over the base effect.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Post {
    #[default]
    None,
    PressGhost {
        colors: Colors,
        color: Color,
        second: Color,
        hold: f32,
        fade: f32,
        curve: Curve,
        size: f32,
    },
    PressRipple {
        colors: Colors,
        color: Color,
        second: Color,
        speed: f32,
        width: f32,
        rings: f32,
        fade: f32,
        curve: Curve,
    },
    PressSplash {
        colors: Colors,
        color: Color,
        second: Color,
        speed: f32,
        fade: f32,
        curve: Curve,
    },
    PressCross {
        colors: Colors,
        color: Color,
        second: Color,
        lines: Lines,
        speed: f32,
        fade: f32,
        curve: Curve,
        size: f32,
    },
    Glitter {
        colors: Colors,
        color: Color,
        second: Color,
        speed: f32,
        density: f32,
    },
    Scanline {
        color: Color,
        speed: f32,
        width: f32,
        angle: f32,
        bounce: bool,
    },
    Breathe {
        speed: f32,
        depth: f32,
    },
    BeatFlash {
        color: Color,
        sensitivity: f32,
    },
    /// Chosen keys in one colour, as for a game's keybinds.
    KeyLights {
        color: Color,
        /// Windows virtual-key codes.
        keys: Vec<u32>,
    },
    /// A colour painted on each of some keys; the rest show what is below.
    KeyColours {
        /// Windows virtual-key code and colour.
        #[serde(default)]
        map: Vec<(u32, Color)>,
    },
    /// Each LED averaged with those within `radius` on the canvas.
    Blur {
        radius: f32,
    },
    /// Bright parts blurred and added back as a halo.
    Glow {
        radius: f32,
        strength: f32,
        threshold: f32,
    },
    /// Lights linger and fade over `fade` seconds.
    Trails {
        fade: f32,
    },
    HueShift {
        degrees: f32,
        /// Tenths of a turn a second.
        speed: f32,
    },
    Saturation {
        amount: f32,
    },
    GammaContrast {
        gamma: f32,
        contrast: f32,
        brightness: f32,
    },
    Posterize {
        levels: f32,
    },
    Invert,
    /// `above` or `below` by brightness, or the colour itself above with `keep`.
    Threshold {
        level: f32,
        keep: bool,
        above: Color,
        below: Color,
    },
    Mirror {
        mode: MirrorMode,
    },
    Flip {
        axis: FlipAxis,
    },
    /// Turned about the canvas centre by `angle` degrees, plus tenths of a turn a second.
    Rotate {
        angle: f32,
        speed: f32,
    },
    /// Darker toward the edges, with `size` of the middle left clear.
    Vignette {
        area: Extent,
        strength: f32,
        size: f32,
    },
    /// Random dimming, like a failing bulb or a candle.
    Flicker {
        per: FlickerPer,
        amount: f32,
        speed: f32,
    },
    /// The brightness or hue below mapped onto a low, mid, high gradient.
    PaletteRemap {
        by: RemapBy,
        low: Color,
        mid: Color,
        high: Color,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PostInfo {
    pub label: Text,
    pub default: Post,
    pub params: Vec<ParamInfo>,
}

/// Which devices a layer is drawn on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    All,
    Keyboards,
    Chosen,
}

/// When a layer shows: always, only while one of its apps runs or is in front, or while a battery is low.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    #[default]
    Always,
    Running,
    Front,
    BatteryLow,
}

/// The apps running now and the one in front, as `app_name` gives them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Apps {
    pub running: HashSet<String>,
    pub front: Option<String>,
}

/// `Game.EXE` and `game` both become `game`.
pub fn app_name(name: &str) -> String {
    let name = name.trim().to_lowercase();
    match name.strip_suffix(".exe") {
        Some(stem) => stem.to_string(),
        None => name,
    }
}

/// What a layer draws: a key or overlay effect, or any base effect filling it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum LayerEffect {
    Post(Post),
    Fill(Effect),
}

/// One layer of the stack over the base effect.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub enabled: bool,
    pub opacity: f32,
    pub blend: Blend,
    pub scope: Scope,
    /// Device ids, for `Scope::Chosen`.
    #[serde(default)]
    pub devices: Vec<String>,
    /// Device ids the layer leaves out, whatever its scope.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    #[serde(default)]
    pub when: When,
    /// Executable names, for `When::Running` and `When::Front`.
    #[serde(default)]
    pub apps: Vec<String>,
    /// For `When::BatteryLow`: a battery's key, or empty for any.
    #[serde(default)]
    pub battery: String,
    /// For `When::BatteryLow`: percent at or under which it counts as low.
    #[serde(default = "low_default")]
    pub low: f32,
    /// Where on the canvas the layer shows.
    #[serde(default)]
    pub mask: Mask,
    #[serde(default)]
    pub mask_invert: bool,
    /// Something live driving the opacity or a parameter.
    #[serde(default)]
    pub modulation: Option<Modulation>,
    pub effect: LayerEffect,
}

/// The part of the canvas a layer is limited to.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mask {
    #[default]
    None,
    /// `[x, y, w, h]` on the canvas, softened over `feather`.
    Region { rect: [f32; 4], feather: f32 },
    /// From hidden at `from` to shown at `to`, measured along `angle` degrees.
    Gradient { angle: f32, from: f32, to: f32 },
    /// Windows virtual-key codes.
    Keys { keys: Vec<u32> },
    Devices { devices: Vec<String> },
    /// Some LEDs of one device, such as a zone.
    Leds { device: String, leds: Vec<u32> },
}

/// A live value that moves a layer's opacity or one of its parameters between `min` and `max`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Modulation {
    pub source: Source,
    /// "opacity" or the name of a number parameter of the layer's effect.
    pub target: String,
    pub min: f32,
    pub max: f32,
    /// Seconds to ease toward a new value.
    #[serde(default)]
    pub smooth: f32,
}

/// Where a modulation reads its 0..=1 value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// Overall loudness.
    Audio,
    /// One of the audio bands, 0 lowest.
    Band { band: usize },
    Beat,
    /// A temperature mapped from `low` to `high` °C.
    Sensor { sensor: String, low: f32, high: f32 },
    /// The average brightness of another layer last frame.
    Layer { index: usize },
    /// A battery's percent, or the lowest one when empty.
    Battery { device: String },
}

fn low_default() -> f32 {
    20.0
}

/// Where layer `i` ends up when layer `from` moves to `to`, or is removed with `None`.
pub fn moved(i: usize, from: usize, to: Option<usize>) -> Option<usize> {
    if i == from {
        return to;
    }
    let after_removal = if i > from { i - 1 } else { i };
    match to {
        Some(to) if after_removal >= to => Some(after_removal + 1),
        _ => Some(after_removal),
    }
}

impl Layer {
    /// Keeps "another layer" modulation pointing at the same layer after a move or removal.
    pub fn follow_move(&mut self, from: usize, to: Option<usize>) {
        if let Some(Modulation {
            source: Source::Layer { index },
            ..
        }) = &mut self.modulation
        {
            match moved(*index, from, to) {
                Some(i) => *index = i,
                None => self.modulation = None,
            }
        }
    }

    pub fn new(effect: LayerEffect) -> Self {
        Layer {
            enabled: true,
            opacity: 1.0,
            blend: Blend::Normal,
            scope: Scope::All,
            devices: Vec::new(),
            exclude: Vec::new(),
            when: When::Always,
            apps: Vec::new(),
            battery: String::new(),
            low: low_default(),
            mask: Mask::None,
            mask_invert: false,
            modulation: None,
            effect,
        }
    }

    /// Whether the layer is on and its apps or batteries let it show.
    pub fn live(&self, apps: &Apps, batteries: &Batteries) -> bool {
        let named = |name: &str| self.apps.iter().any(|a| app_name(a) == name);
        self.enabled
            && match self.when {
                When::Always => true,
                When::Running => apps.running.iter().any(|r| named(r)),
                When::Front => apps.front.as_deref().is_some_and(named),
                When::BatteryLow => battery_low(batteries, &self.battery, self.low),
            }
    }

    /// `below` with this layer drawn over it.
    pub fn apply(&self, below: Color, x: f32, y: f32, t: f32, inputs: &Inputs) -> Color {
        let (color, k) = match &self.effect {
            LayerEffect::Post(p) => p.render(x, y, t, inputs),
            LayerEffect::Fill(e) => (e.sample(x, y, t, inputs), 1.0),
        };
        mix(below, color, k * self.opacity.clamp(0.0, 1.0), self.blend)
    }

    /// `below` with a colour this layer worked out ahead drawn over it, or left alone without one.
    pub fn over(&self, below: Color, color: Option<Color>) -> Color {
        match color {
            Some(c) => mix(below, c, self.opacity.clamp(0.0, 1.0), self.blend),
            None => below,
        }
    }

    /// The key colour map of a key colours layer, as a table.
    pub fn key_table(&self) -> Option<KeyTable> {
        match &self.effect {
            LayerEffect::Post(Post::KeyColours { map }) => Some(crate::key_table(map)),
            _ => None,
        }
    }

    pub fn uses_keys(&self) -> bool {
        self.enabled && matches!(&self.effect, LayerEffect::Post(p) if p.uses_keys())
    }

    pub fn uses_audio(&self) -> bool {
        self.enabled
            && match &self.effect {
                LayerEffect::Post(p) => p.uses_audio(),
                LayerEffect::Fill(e) => e.uses_audio(),
            }
    }

    pub fn uses_screen(&self) -> bool {
        self.enabled && matches!(&self.effect, LayerEffect::Fill(e) if e.uses_screen())
    }

    /// True when the layer is on and drawn on `device`.
    pub fn covers(&self, device: &Device) -> bool {
        self.enabled
            && !self.exclude.contains(&device.id)
            && match self.scope {
                Scope::All => true,
                Scope::Keyboards => device.kind == DeviceKind::Keyboard,
                Scope::Chosen => self.devices.contains(&device.id),
            }
    }
}

const WHITE: Color = Color(255, 255, 255);
const ORANGE: Color = Color(255, 106, 0);
const CYAN: Color = Color(0, 200, 255);
const VIOLET: Color = Color(150, 60, 255);

fn choice(name: &'static str, label: &'static str, options: Vec<&'static str>) -> ParamInfo {
    ParamInfo {
        name: name.into(),
        label: label.into(),
        control: Control::Choice {
            options: options.into_iter().map(Text::from).collect(),
        },
    }
}

fn shape(curve: Curve, k: f32) -> f32 {
    match curve {
        Curve::Linear => k,
        Curve::Smooth => smooth(k),
        Curve::Quick => k * k,
        Curve::Slow => k.sqrt(),
    }
}

/// How lit a press still is: full for `hold` seconds, then gone over `fade`.
fn life(p: &Press, hold: f32, fade: f32, curve: Curve) -> f32 {
    let k = if p.age < hold {
        1.0
    } else {
        1.0 - (p.age - hold) / fade.max(0.05)
    };
    if k.is_nan() {
        0.0
    } else {
        shape(curve, k.clamp(0.0, 1.0))
    }
}

/// The colour a press shows when `left` of its life remains.
fn shade(colors: Colors, color: Color, second: Color, p: &Press, t: f32, left: f32) -> Color {
    match colors {
        Colors::Single => color,
        Colors::FadeToSecond => second.lerp(color, left),
        Colors::Rainbow => Color::hsv((t - p.age) * 0.37, 1.0, 1.0),
        Colors::Random => Color::hsv(hash(p.seed as i32, 7, 3), 1.0, 1.0),
        Colors::ByPosition => Color::hsv(p.x, 1.0, 1.0),
    }
}

/// 1 inside the key, `size` keys across, softening over its outer fifth.
fn on_key(x: f32, y: f32, p: &Press, size: f32) -> f32 {
    let (rx, ry) = (p.hw.max(1e-4) * size, p.hh.max(1e-4) * size);
    let d = ((x - p.x) / rx).hypot((y - p.y) / ry);
    smooth(((1.0 - d) * 5.0).clamp(0.0, 1.0))
}

/// The brightest press at this point: how lit, and how much of its life is left.
fn strongest(inputs: &Inputs, f: impl Fn(&Press) -> (f32, f32)) -> Option<(f32, f32, &Press)> {
    inputs
        .presses
        .iter()
        .map(|p| {
            let (k, left) = f(p);
            (k, left, p)
        })
        .filter(|(k, _, _)| *k > 0.0)
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

/// `over` laid on `base` with `blend`, showing `k` of it.
pub fn mix(base: Color, over: Color, k: f32, blend: Blend) -> Color {
    let k = if k.is_nan() { 0.0 } else { k.clamp(0.0, 1.0) };
    match blend {
        Blend::Normal => base.lerp(over, k),
        Blend::Add => {
            let f = |a: u8, b: u8| (a as f32 + b as f32 * k).min(255.0).round() as u8;
            Color(f(base.0, over.0), f(base.1, over.1), f(base.2, over.2))
        }
        Blend::Screen => {
            let f = |a: u8, b: u8| 255 - ((255 - a) as u16 * (255 - b) as u16 / 255) as u8;
            base.lerp(
                Color(f(base.0, over.0), f(base.1, over.1), f(base.2, over.2)),
                k,
            )
        }
        Blend::Multiply => {
            let f = |a: u8, b: u8| (a as u16 * b as u16 / 255) as u8;
            base.lerp(
                Color(f(base.0, over.0), f(base.1, over.1), f(base.2, over.2)),
                k,
            )
        }
        Blend::Tint => {
            let level = base.0.max(base.1).max(base.2) as f32 / 255.0;
            base.lerp(over.scale(level), k)
        }
        Blend::Overlay => per_channel(base, over, k, |a, b| {
            if a < 0.5 {
                2.0 * a * b
            } else {
                1.0 - 2.0 * (1.0 - a) * (1.0 - b)
            }
        }),
        Blend::Lighten => per_channel(base, over, k, f32::max),
        Blend::Darken => per_channel(base, over, k, f32::min),
        Blend::Difference => per_channel(base, over, k, |a, b| (a - b).abs()),
        Blend::SoftLight => per_channel(base, over, k, |a, b| (1.0 - 2.0 * b) * a * a + 2.0 * b * a),
    }
}

/// `base` toward `f` of each channel pair, in 0..=1, by `k`.
fn per_channel(base: Color, over: Color, k: f32, f: impl Fn(f32, f32) -> f32) -> Color {
    let g = |a: u8, b: u8| unit(f(a as f32 / 255.0, b as f32 / 255.0));
    base.lerp(Color(g(base.0, over.0), g(base.1, over.1), g(base.2, over.2)), k)
}

fn unit(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// `v` held to `lo..=hi`, or `or` when it is not a number.
fn num(v: f32, lo: f32, hi: f32, or: f32) -> f32 {
    if v.is_nan() { or } else { v.clamp(lo, hi) }
}

fn luma(c: Color) -> f32 {
    (0.299 * c.0 as f32 + 0.587 * c.1 as f32 + 0.114 * c.2 as f32) / 255.0
}

/// Hue, saturation and value, each 0..1.
fn to_hsv(c: Color) -> (f32, f32, f32) {
    let (r, g, b) = (c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, if max > 0.0 { d / max } else { 0.0 }, max)
}

/// Widest search a canvas-reading filter makes, so a query stays within a bounded number of cells.
const MAX_RADIUS: f32 = 0.2;
/// How far a mirrored or turned point looks for an LED.
const REACH: f32 = 0.04;

/// What is below at canvas point `x`, `y`, or `own` when no LED is near it.
fn below_at(pass: &Pass, below: &[Color], x: f32, y: f32, own: Color) -> Color {
    if !(x.is_finite() && y.is_finite()) {
        return own;
    }
    pass.leds.nearest(x, y, REACH).map_or(own, |j| below[j])
}

/// The average of `f` over the LEDs within `r` of LED `i`.
fn spread(pass: &Pass, i: usize, r: f32, f: impl Fn(usize) -> [f32; 3]) -> [f32; 3] {
    let (x, y) = pass.leds.pos[i];
    let mut sum = [0.0; 3];
    let mut n = 0.0;
    if x.is_finite() && y.is_finite() {
        pass.leds.near(x, y, r, |j, _| {
            let c = f(j);
            sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
            n += 1.0;
        });
    }
    if n == 0.0 {
        return f(i);
    }
    sum.map(|s| s / n)
}

fn rgb(c: Color) -> [f32; 3] {
    [c.0 as f32, c.1 as f32, c.2 as f32]
}

fn from_rgb(c: [f32; 3]) -> Color {
    let f = |v: f32| v.clamp(0.0, 255.0).round() as u8;
    Color(f(c[0]), f(c[1]), f(c[2]))
}

impl Post {
    /// True for layers that change what is under them rather than draw over it.
    pub fn is_filter(&self) -> bool {
        matches!(
            self,
            Post::Blur { .. }
                | Post::Glow { .. }
                | Post::Trails { .. }
                | Post::HueShift { .. }
                | Post::Saturation { .. }
                | Post::GammaContrast { .. }
                | Post::Posterize { .. }
                | Post::Invert
                | Post::Threshold { .. }
                | Post::Mirror { .. }
                | Post::Flip { .. }
                | Post::Rotate { .. }
                | Post::Vignette { .. }
                | Post::Flicker { .. }
                | Post::PaletteRemap { .. }
        )
    }

    /// The new colour of each LED of `pass`, worked out from `below`, which holds every LED.
    pub fn filter(&self, scratch: &mut Scratch, pass: &Pass, below: &[Color], out: &mut Vec<Color>) {
        out.clear();
        let each = |out: &mut Vec<Color>, f: &dyn Fn(usize, Color) -> Color| {
            out.extend(pass.covered.iter().map(|&i| f(i, below[i])));
        };
        let pos = &pass.leds.pos;
        // Tenths of a turn a second, as an offset in turns.
        let spin = |speed: f32| {
            let v = pass.t * num(speed, -5.0, 5.0, 0.0) * 0.1;
            if v.is_finite() { v } else { 0.0 }
        };
        match *self {
            Post::Blur { radius } => {
                let r = num(radius, 0.0, MAX_RADIUS, 0.0);
                each(out, &|i, _| from_rgb(spread(pass, i, r, |j| rgb(below[j]))));
            }
            Post::Glow {
                radius,
                strength,
                threshold,
            } => {
                let r = num(radius, 0.0, MAX_RADIUS, 0.0);
                let s = num(strength, 0.0, 3.0, 0.0);
                let th = num(threshold, 0.0, 1.0, 1.0);
                let bright = |j: usize| {
                    let c = below[j];
                    let w = ((luma(c) - th) / (1.0 - th).max(1e-3)).clamp(0.0, 1.0);
                    rgb(c).map(|v| v * w)
                };
                each(out, &|i, c| {
                    let halo = spread(pass, i, r, bright);
                    let c = rgb(c);
                    from_rgb([0, 1, 2].map(|k| c[k] + halo[k] * s))
                });
            }
            Post::Trails { fade } => {
                let n = pass.leds.len() * 3;
                let last = &mut scratch.floats;
                if last.len() != n {
                    last.clear();
                    last.resize(n, 0.0);
                }
                // Down to 1% after `fade` seconds.
                let keep = (-pass.dt.max(0.0) * 4.6 / num(fade, 0.01, 60.0, 1.0)).exp();
                for &i in pass.covered {
                    let c = rgb(below[i]);
                    let slot = &mut last[i * 3..i * 3 + 3];
                    for k in 0..3 {
                        slot[k] = (slot[k] * keep).max(c[k]);
                    }
                    out.push(from_rgb([slot[0], slot[1], slot[2]]));
                }
            }
            Post::HueShift { degrees, speed } => {
                let shift = num(degrees, -360.0, 360.0, 0.0) / 360.0 + spin(speed);
                each(out, &|_, c| {
                    let (h, s, v) = to_hsv(c);
                    Color::hsv(h + shift, s, v)
                });
            }
            Post::Saturation { amount } => {
                let a = num(amount, 0.0, 3.0, 1.0);
                each(out, &|_, c| {
                    let l = luma(c) * 255.0;
                    from_rgb(rgb(c).map(|v| l + (v - l) * a))
                });
            }
            Post::GammaContrast {
                gamma,
                contrast,
                brightness,
            } => {
                let g = num(gamma, 0.2, 3.0, 1.0);
                let ct = num(contrast, 0.0, 3.0, 1.0);
                let b = num(brightness, 0.0, 2.0, 1.0);
                each(out, &|_, c| {
                    from_rgb(rgb(c).map(|v| (((v / 255.0).powf(g) - 0.5) * ct + 0.5) * b * 255.0))
                });
            }
            Post::Posterize { levels } => {
                let steps = num(levels, 2.0, 8.0, 2.0).round() - 1.0;
                each(out, &|_, c| {
                    from_rgb(rgb(c).map(|v| (v / 255.0 * steps).round() / steps * 255.0))
                });
            }
            Post::Invert => each(out, &|_, c| Color(255 - c.0, 255 - c.1, 255 - c.2)),
            Post::Threshold {
                level,
                keep,
                above,
                below: under,
            } => {
                let lv = num(level, 0.0, 1.0, 0.5);
                each(out, &|_, c| match (luma(c) >= lv, keep) {
                    (true, true) => c,
                    (true, false) => above,
                    (false, _) => under,
                });
            }
            Post::Mirror { mode } => each(out, &|i, c| {
                let (x, y) = pos[i];
                let (sx, sy) = match mode {
                    MirrorMode::LeftToRight => (x.min(1.0 - x), y),
                    MirrorMode::RightToLeft => (x.max(1.0 - x), y),
                    MirrorMode::TopToBottom => (x, y.min(1.0 - y)),
                    MirrorMode::BottomToTop => (x, y.max(1.0 - y)),
                    MirrorMode::Quad => (x.min(1.0 - x), y.min(1.0 - y)),
                };
                if (sx, sy) == (x, y) { c } else { below_at(pass, below, sx, sy, c) }
            }),
            Post::Flip { axis } => each(out, &|i, c| {
                let (x, y) = pos[i];
                let sx = if axis == FlipAxis::Vertical { x } else { 1.0 - x };
                let sy = if axis == FlipAxis::Horizontal { y } else { 1.0 - y };
                below_at(pass, below, sx, sy, c)
            }),
            Post::Rotate { angle, speed } => {
                let turn = num(angle, -360.0, 360.0, 0.0) / 360.0 + spin(speed);
                let (sin, cos) = (turn.rem_euclid(1.0) * std::f32::consts::TAU).sin_cos();
                each(out, &|i, c| {
                    let (dx, dy) = (pos[i].0 - 0.5, pos[i].1 - 0.5);
                    let (sx, sy) = (0.5 + dx * cos + dy * sin, 0.5 - dx * sin + dy * cos);
                    below_at(pass, below, sx, sy, c)
                });
            }
            Post::Vignette {
                area,
                strength,
                size,
            } => {
                let s = num(strength, 0.0, 1.0, 0.0);
                let z = num(size, 0.0, 0.95, 0.5);
                let group = |i: usize| match area {
                    Extent::Device => pass.leds.device[i] as usize,
                    Extent::Canvas => 0,
                };
                let bounds = scratch.get::<Vec<[f32; 4]>>();
                let groups = match area {
                    Extent::Device => pass.leds.devices.len(),
                    Extent::Canvas => 1,
                };
                bounds.clear();
                bounds.resize(groups, [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY]);
                for &i in pass.covered {
                    let (x, y) = pos[i];
                    let b = &mut bounds[group(i)];
                    *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                }
                let bounds = &*bounds;
                each(out, &|i, c| {
                    let [x0, y0, x1, y1] = bounds[group(i)];
                    let off = |lo: f32, hi: f32, v: f32| {
                        let half = (hi - lo) * 0.5;
                        if half > 1e-4 { (v - lo - half) / half } else { 0.0 }
                    };
                    let d = off(x0, x1, pos[i].0).hypot(off(y0, y1, pos[i].1)).min(1.0);
                    c.scale(1.0 - s * smooth(((d - z) / (1.0 - z)).clamp(0.0, 1.0)))
                });
            }
            Post::Flicker { per, amount, speed } => {
                let a = num(amount, 0.0, 1.0, 0.0);
                let step = pass.t * num(speed, 0.1, 10.0, 1.0) * 8.0;
                let step = if step.is_finite() { step } else { 0.0 };
                let (n, f) = (step.floor() as i32, smooth(step - step.floor()));
                each(out, &|i, c| {
                    let seed = match per {
                        FlickerPer::Led => i as i32,
                        FlickerPer::Canvas => -1,
                    };
                    let v = hash(seed, n, 41) + (hash(seed, n.wrapping_add(1), 41) - hash(seed, n, 41)) * f;
                    c.scale(1.0 - a * v * v)
                });
            }
            Post::PaletteRemap { by, low, mid, high } => each(out, &|_, c| {
                let (v, level) = match by {
                    RemapBy::Brightness => (luma(c), 1.0),
                    RemapBy::Hue => {
                        let (h, _, v) = to_hsv(c);
                        (h, v)
                    }
                };
                let g = if v < 0.5 {
                    low.lerp(mid, v * 2.0)
                } else {
                    mid.lerp(high, v * 2.0 - 1.0)
                };
                g.scale(level)
            }),
            _ => out.extend(pass.covered.iter().map(|&i| below[i])),
        }
    }

    /// The colour and coverage of each LED of `pass`.
    pub fn draw(&self, _scratch: &mut Scratch, pass: &Pass, out: &mut Vec<(Color, f32)>) {
        out.clear();
        out.extend(pass.covered.iter().map(|&i| {
            let (x, y) = pass.leds.pos[i];
            self.render(x, y, pass.t, pass.inputs)
        }));
    }

    pub fn catalog() -> Vec<PostInfo> {
        let colors = || {
            choice(
                "colors",
                "Colours",
                vec![
                    "single",
                    "fade_to_second",
                    "rainbow",
                    "random",
                    "by_position",
                ],
            )
        };
        let main = || color("color", "Colour");
        let second = || color("second", "Second colour");
        let speed = || range("speed", "Speed", 0.1, 5.0, 0.05);
        let fade = || range("fade", "Fade time", 0.1, 4.0, 0.05);
        let curve = || {
            choice(
                "curve",
                "Fade curve",
                vec!["linear", "smooth", "quick", "slow"],
            )
        };
        let radius = || range("radius", "Radius", 0.01, MAX_RADIUS, 0.01);
        let spin = || range("speed", "Spin", -5.0, 5.0, 0.05);
        vec![
            PostInfo {
                label: "Key ghosting".into(),
                default: Post::PressGhost {
                    colors: Colors::Single,
                    color: WHITE,
                    second: VIOLET,
                    hold: 0.1,
                    fade: 1.0,
                    curve: Curve::Smooth,
                    size: 1.0,
                },
                params: vec![
                    colors(),
                    main(),
                    second(),
                    range("hold", "Hold", 0.0, 2.0, 0.05),
                    fade(),
                    curve(),
                    range("size", "Size", 0.5, 4.0, 0.1),
                ],
            },
            PostInfo {
                label: "Key ripple".into(),
                default: Post::PressRipple {
                    colors: Colors::Single,
                    color: ORANGE,
                    second: VIOLET,
                    speed: 1.5,
                    width: 0.05,
                    rings: 1.0,
                    fade: 1.0,
                    curve: Curve::Smooth,
                },
                params: vec![
                    colors(),
                    main(),
                    second(),
                    speed(),
                    range("width", "Width", 0.01, 0.3, 0.01),
                    range("rings", "Rings", 1.0, 5.0, 1.0),
                    fade(),
                    curve(),
                ],
            },
            PostInfo {
                label: "Key splash".into(),
                default: Post::PressSplash {
                    colors: Colors::Single,
                    color: CYAN,
                    second: VIOLET,
                    speed: 1.0,
                    fade: 0.8,
                    curve: Curve::Smooth,
                },
                params: vec![colors(), main(), second(), speed(), fade(), curve()],
            },
            PostInfo {
                label: "Key crosshair".into(),
                default: Post::PressCross {
                    colors: Colors::Single,
                    color: WHITE,
                    second: VIOLET,
                    lines: Lines::Both,
                    speed: 2.0,
                    fade: 0.8,
                    curve: Curve::Smooth,
                    size: 1.0,
                },
                params: vec![
                    colors(),
                    main(),
                    second(),
                    choice("lines", "Lines", vec!["both", "row", "column"]),
                    speed(),
                    fade(),
                    curve(),
                    range("size", "Thickness", 0.5, 3.0, 0.1),
                ],
            },
            PostInfo {
                label: "Glitter".into(),
                default: Post::Glitter {
                    colors: Colors::Single,
                    color: WHITE,
                    second: VIOLET,
                    speed: 1.0,
                    density: 0.05,
                },
                params: vec![
                    colors(),
                    main(),
                    second(),
                    speed(),
                    range("density", "Density", 0.01, 0.5, 0.01),
                ],
            },
            PostInfo {
                label: "Scanline".into(),
                default: Post::Scanline {
                    color: WHITE,
                    speed: 1.0,
                    width: 0.15,
                    angle: 0.0,
                    bounce: false,
                },
                params: vec![
                    main(),
                    speed(),
                    range("width", "Width", 0.05, 1.0, 0.05),
                    range("angle", "Angle", 0.0, 360.0, 1.0),
                    toggle("bounce", "Bounce back"),
                ],
            },
            PostInfo {
                label: "Breathe".into(),
                default: Post::Breathe {
                    speed: 1.0,
                    depth: 0.7,
                },
                params: vec![speed(), range("depth", "Depth", 0.0, 1.0, 0.05)],
            },
            PostInfo {
                label: "Beat flash".into(),
                default: Post::BeatFlash {
                    color: WHITE,
                    sensitivity: 1.5,
                },
                params: vec![main(), range("sensitivity", "Sensitivity", 0.2, 5.0, 0.05)],
            },
            PostInfo {
                label: "Chosen keys".into(),
                default: Post::KeyLights {
                    color: ORANGE,
                    keys: vec![0x57, 0x41, 0x53, 0x44],
                },
                params: vec![
                    main(),
                    ParamInfo {
                        name: "keys".into(),
                        label: "Keys".into(),
                        control: Control::Keys,
                    },
                ],
            },
            PostInfo {
                label: "Key colours".into(),
                default: Post::KeyColours { map: Vec::new() },
                params: vec![ParamInfo {
                    name: "map".into(),
                    label: "Key colours".into(),
                    control: Control::KeyColours,
                }],
            },
            PostInfo {
                label: "Blur".into(),
                default: Post::Blur { radius: 0.05 },
                params: vec![radius()],
            },
            PostInfo {
                label: "Glow".into(),
                default: Post::Glow {
                    radius: 0.06,
                    strength: 1.0,
                    threshold: 0.5,
                },
                params: vec![
                    radius(),
                    range("strength", "Strength", 0.0, 3.0, 0.05),
                    range("threshold", "Threshold", 0.0, 1.0, 0.05),
                ],
            },
            PostInfo {
                label: "Trails".into(),
                default: Post::Trails { fade: 1.0 },
                params: vec![range("fade", "Fade time", 0.05, 5.0, 0.05)],
            },
            PostInfo {
                label: "Hue shift".into(),
                default: Post::HueShift {
                    degrees: 90.0,
                    speed: 0.0,
                },
                params: vec![range("degrees", "Shift", 0.0, 360.0, 1.0), spin()],
            },
            PostInfo {
                label: "Saturation".into(),
                default: Post::Saturation { amount: 1.5 },
                params: vec![range("amount", "Saturation", 0.0, 3.0, 0.05)],
            },
            PostInfo {
                label: "Gamma and contrast".into(),
                default: Post::GammaContrast {
                    gamma: 1.0,
                    contrast: 1.2,
                    brightness: 1.0,
                },
                params: vec![
                    range("gamma", "Gamma", 0.2, 3.0, 0.05),
                    range("contrast", "Contrast", 0.0, 3.0, 0.05),
                    range("brightness", "Brightness", 0.0, 2.0, 0.05),
                ],
            },
            PostInfo {
                label: "Posterize".into(),
                default: Post::Posterize { levels: 3.0 },
                params: vec![range("levels", "Levels", 2.0, 8.0, 1.0)],
            },
            PostInfo {
                label: "Invert".into(),
                default: Post::Invert,
                params: vec![],
            },
            PostInfo {
                label: "Threshold".into(),
                default: Post::Threshold {
                    level: 0.5,
                    keep: false,
                    above: WHITE,
                    below: Color::BLACK,
                },
                params: vec![
                    range("level", "Level", 0.0, 1.0, 0.05),
                    toggle("keep", "Keep colour above"),
                    color("above", "Colour above"),
                    color("below", "Colour below"),
                ],
            },
            PostInfo {
                label: "Mirror".into(),
                default: Post::Mirror {
                    mode: MirrorMode::LeftToRight,
                },
                params: vec![choice(
                    "mode",
                    "Mirror",
                    vec![
                        "left_to_right",
                        "right_to_left",
                        "top_to_bottom",
                        "bottom_to_top",
                        "quad",
                    ],
                )],
            },
            PostInfo {
                label: "Flip".into(),
                default: Post::Flip {
                    axis: FlipAxis::Horizontal,
                },
                params: vec![choice("axis", "Flip", vec!["horizontal", "vertical", "both"])],
            },
            PostInfo {
                label: "Rotate".into(),
                default: Post::Rotate {
                    angle: 180.0,
                    speed: 0.0,
                },
                params: vec![range("angle", "Angle", 0.0, 360.0, 1.0), spin()],
            },
            PostInfo {
                label: "Vignette".into(),
                default: Post::Vignette {
                    area: Extent::Device,
                    strength: 0.7,
                    size: 0.4,
                },
                params: vec![
                    choice("area", "Edges of", vec!["device", "canvas"]),
                    range("strength", "Strength", 0.0, 1.0, 0.05),
                    range("size", "Clear middle", 0.0, 0.95, 0.05),
                ],
            },
            PostInfo {
                label: "Flicker".into(),
                default: Post::Flicker {
                    per: FlickerPer::Led,
                    amount: 0.5,
                    speed: 1.0,
                },
                params: vec![
                    choice("per", "Flicker", vec!["each_light", "canvas"]),
                    range("amount", "Amount", 0.0, 1.0, 0.05),
                    range("speed", "Speed", 0.1, 10.0, 0.1),
                ],
            },
            PostInfo {
                label: "Palette remap".into(),
                default: Post::PaletteRemap {
                    by: RemapBy::Brightness,
                    low: Color::BLACK,
                    mid: ORANGE,
                    high: WHITE,
                },
                params: vec![
                    choice("by", "Map by", vec!["brightness", "hue"]),
                    color("low", "Low colour"),
                    color("mid", "Mid colour"),
                    color("high", "High colour"),
                ],
            },
        ]
    }

    /// True when the layer reads `Inputs::presses`.
    pub fn uses_keys(&self) -> bool {
        matches!(
            self,
            Post::PressRipple { .. }
                | Post::PressGhost { .. }
                | Post::PressSplash { .. }
                | Post::PressCross { .. }
        )
    }

    /// True when the layer reads `Inputs::audio`.
    pub fn uses_audio(&self) -> bool {
        matches!(self, Post::BeatFlash { .. })
    }

    /// The layer's colour at `x`, `y` and how much of it shows, 0..=1.
    pub fn render(&self, x: f32, y: f32, t: f32, inputs: &Inputs) -> (Color, f32) {
        match *self {
            Post::None => (Color::BLACK, 0.0),
            Post::PressRipple {
                colors,
                color,
                second,
                speed,
                width,
                rings,
                fade,
                curve,
            } => {
                let rings = rings.clamp(1.0, 8.0).round();
                let half = (width * 0.5).max(1e-3);
                let hit = strongest(inputs, |p| {
                    let off = (x - p.x).hypot(y - p.y) - p.age * speed * 0.3;
                    // Later rings trail the first, one ring width and a gap apart.
                    let gap = width * 2.5;
                    let n = (-off / gap).round().clamp(0.0, rings - 1.0);
                    let ring = smooth((1.0 - (off + n * gap).abs() / half).clamp(0.0, 1.0));
                    let left = life(p, 0.0, fade, Curve::Linear);
                    (ring * shape(curve, left), left)
                });
                match hit {
                    Some((k, left, p)) => (shade(colors, color, second, p, t, left), k),
                    None => (Color::BLACK, 0.0),
                }
            }
            Post::PressGhost {
                colors,
                color,
                second,
                hold,
                fade,
                curve,
                size,
            } => {
                let hit = strongest(inputs, |p| {
                    let left = life(p, hold, fade, Curve::Linear);
                    (on_key(x, y, p, size) * shape(curve, left), left)
                });
                match hit {
                    Some((k, left, p)) => (shade(colors, color, second, p, t, left), k),
                    None => (Color::BLACK, 0.0),
                }
            }
            Post::PressSplash {
                colors,
                color,
                second,
                speed,
                fade,
                curve,
            } => {
                let hit = strongest(inputs, |p| {
                    let reach = p.hw.max(p.hh) + p.age * speed * 0.3;
                    let edge = (x - p.x).hypot(y - p.y) / reach.max(1e-4);
                    let disc = smooth(((1.0 - edge) * 4.0).clamp(0.0, 1.0));
                    let left = life(p, 0.0, fade, Curve::Linear);
                    (disc * shape(curve, left), left)
                });
                match hit {
                    Some((k, left, p)) => (shade(colors, color, second, p, t, left), k),
                    None => (Color::BLACK, 0.0),
                }
            }
            Post::PressCross {
                colors,
                color,
                second,
                lines,
                speed,
                fade,
                curve,
                size,
            } => {
                let hit = strongest(inputs, |p| {
                    let reach = p.age * speed * 0.5;
                    let (dx, dy) = ((x - p.x).abs(), (y - p.y).abs());
                    let row = lines != Lines::Column && dy <= p.hh * size && dx <= p.hw + reach;
                    let col = lines != Lines::Row && dx <= p.hw * size && dy <= p.hh + reach;
                    let left = life(p, 0.0, fade, Curve::Linear);
                    let k = if row || col { shape(curve, left) } else { 0.0 };
                    (k, left)
                });
                match hit {
                    Some((k, left, p)) => (shade(colors, color, second, p, t, left), k),
                    None => (Color::BLACK, 0.0),
                }
            }
            Post::Glitter {
                colors,
                color,
                second,
                speed,
                density,
            } => {
                let (cx, cy) = ((x * 256.0).floor() as i32, (y * 256.0).floor() as i32);
                let time = t * speed * 2.0 + hash(cx, cy, -2);
                let bucket = time.floor();
                if hash(cx, cy, bucket as i32 ^ 0x5bd1) >= density {
                    return (Color::BLACK, 0.0);
                }
                let k = (std::f32::consts::PI * (time - bucket)).sin();
                let c = match colors {
                    Colors::Single => color,
                    Colors::FadeToSecond => second.lerp(color, k),
                    Colors::Rainbow | Colors::Random => {
                        Color::hsv(hash(cx, cy, bucket as i32), 1.0, 1.0)
                    }
                    Colors::ByPosition => Color::hsv(x, 1.0, 1.0),
                };
                (c, k)
            }
            Post::Scanline {
                color,
                speed,
                width,
                angle,
                bounce,
            } => {
                let mut phase = t * speed * 0.2;
                if bounce {
                    // Back and forth across the canvas, the band fully off it at each end.
                    phase = 1.0 - (phase.rem_euclid(2.0) - 1.0).abs();
                    let d = along(x, y, angle) - (phase * (1.0 + width) - width * 0.5);
                    let k = smooth((1.0 - d.abs() / (width * 0.5).max(1e-3)).clamp(0.0, 1.0));
                    return (color, k);
                }
                let k = band(along(x, y, angle) - phase, width);
                (color, k)
            }
            Post::Breathe { speed, depth } => {
                let dip = 0.5 + 0.5 * (t * speed * 2.0).cos();
                (Color::BLACK, depth.clamp(0.0, 1.0) * (1.0 - dip))
            }
            Post::BeatFlash { color, sensitivity } => {
                let level = (inputs.audio.level * sensitivity).clamp(0.0, 1.0);
                (color, level * level)
            }
            Post::KeyLights { color, ref keys } => {
                let lit = keys.iter().any(|&vk| key_at(vk, x, y, &inputs.keyboards));
                (color, if lit { 1.0 } else { 0.0 })
            }
            Post::KeyColours { ref map } => map
                .iter()
                .find(|&&(vk, _)| key_at(vk, x, y, &inputs.keyboards))
                .map_or((Color::BLACK, 0.0), |&(_, c)| (c, 1.0)),
            // Filters need the colours below, so draw nothing here.
            _ => (Color::BLACK, 0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioFrame, BatteryLevel, Leds};

    const BASE: Color = Color(10, 40, 90);

    fn press(x: f32, y: f32, age: f32) -> Press {
        Press {
            x,
            y,
            age,
            hw: 0.02,
            hh: 0.08,
            seed: 1,
        }
    }

    fn keys(age: f32) -> Inputs {
        Inputs {
            presses: vec![press(0.5, 0.5, age)],
            ..Inputs::default()
        }
    }

    fn busy() -> Inputs {
        Inputs {
            audio: AudioFrame {
                level: 0.8,
                ..AudioFrame::default()
            },
            presses: vec![press(0.3, 0.7, 0.3), press(0.8, 0.9, 0.05)],
            ..Inputs::default()
        }
    }

    trait On {
        fn apply(&self, base: Color, x: f32, y: f32, t: f32, inputs: &Inputs) -> Color;
    }

    impl On for Post {
        fn apply(&self, base: Color, x: f32, y: f32, t: f32, inputs: &Inputs) -> Color {
            let (c, k) = self.render(x, y, t, inputs);
            mix(base, c, k, Blend::Normal)
        }
    }

    fn ghost(colors: Colors, hold: f32, curve: Curve) -> Post {
        Post::PressGhost {
            colors,
            color: WHITE,
            second: Color(255, 0, 0),
            hold,
            fade: 1.0,
            curve,
            size: 1.0,
        }
    }

    fn plain_ghost() -> Post {
        ghost(Colors::Single, 0.0, Curve::Smooth)
    }

    #[test]
    fn catalog_covers_every_field_with_a_matching_control() {
        for info in Post::catalog() {
            let json = serde_json::to_value(&info.default).unwrap();
            let fields = json.as_object().unwrap();
            assert_eq!(fields.len() - 1, info.params.len(), "{}", info.label);
            for p in &info.params {
                let value = &fields[p.name.as_ref()];
                match &p.control {
                    Control::Range { min, max, step } => {
                        let v = value.as_f64().unwrap() as f32;
                        assert!(
                            min < max && *step > 0.0 && (*min..=*max).contains(&v),
                            "{} {}",
                            info.label,
                            p.name
                        );
                    }
                    Control::Color => assert_eq!(value.as_array().unwrap().len(), 3),
                    Control::Toggle => assert!(value.is_boolean()),
                    Control::Keys | Control::KeyColours | Control::Stops { .. } => {
                        assert!(value.is_array())
                    }
                    Control::Sensor | Control::Battery | Control::Text { .. } => assert!(value.is_string()),
                    Control::Choice { options } => {
                        assert!(
                            options.iter().any(|o| o == value.as_str().unwrap()),
                            "{} {}",
                            info.label,
                            p.name
                        );
                        for o in options {
                            let mut v = json.clone();
                            v[p.name.as_ref()] = serde_json::json!(o);
                            serde_json::from_value::<Post>(v).unwrap();
                        }
                    }
                }
            }
            let back: Post = serde_json::from_value(json).unwrap();
            assert_eq!(back, info.default);
        }
    }

    #[test]
    fn kinds_differ_from_base_effects() {
        let base: Vec<String> = crate::Effect::catalog()
            .iter()
            .map(|i| {
                serde_json::to_value(&i.default).unwrap()["kind"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        for info in Post::catalog() {
            let kind = serde_json::to_value(&info.default).unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_string();
            assert!(!base.contains(&kind), "{kind}");
        }
    }

    #[test]
    fn none_leaves_the_base_alone() {
        assert_eq!(Post::None.apply(BASE, 0.5, 0.5, 1.0, &busy()), BASE);
    }

    #[test]
    fn input_flags_match_what_the_layer_reads() {
        let busy = busy();
        let audio = Inputs {
            audio: busy.audio,
            ..Inputs::default()
        };
        let presses = Inputs {
            presses: busy.presses.clone(),
            ..Inputs::default()
        };
        for info in Post::catalog() {
            let e = &info.default;
            let reacts = |inputs: &Inputs| {
                (0..=40).any(|i| {
                    (0..=40).any(|j| {
                        let (x, y) = (i as f32 / 40.0, j as f32 / 40.0);
                        e.apply(BASE, x, y, 2.5, inputs)
                            != e.apply(BASE, x, y, 2.5, &Inputs::default())
                    })
                })
            };
            assert_eq!(e.uses_audio(), reacts(&audio), "{}", info.label);
            assert_eq!(e.uses_keys(), reacts(&presses), "{}", info.label);
        }
    }

    #[test]
    fn ghosting_lights_only_the_key_then_goes_out() {
        let e = plain_ghost();
        assert_eq!(e.apply(BASE, 0.5, 0.5, 0.0, &keys(0.0)), WHITE);
        assert_eq!(e.apply(BASE, 0.54, 0.5, 0.0, &keys(0.0)), BASE);
        assert_eq!(e.apply(BASE, 0.5, 0.66, 0.0, &keys(0.0)), BASE);
        let half = e.apply(BASE, 0.5, 0.5, 0.0, &keys(0.5));
        assert!(half != WHITE && half != BASE, "{half:?}");
        assert_eq!(e.apply(BASE, 0.5, 0.5, 0.0, &keys(1.0)), BASE);
    }

    #[test]
    fn ghosting_holds_before_fading() {
        let e = ghost(Colors::Single, 0.5, Curve::Smooth);
        assert_eq!(e.apply(BASE, 0.5, 0.5, 0.0, &keys(0.4)), WHITE);
    }

    #[test]
    fn curves_shape_the_fade() {
        let at = |curve| {
            let c =
                ghost(Colors::Single, 0.0, curve).apply(Color::BLACK, 0.5, 0.5, 0.0, &keys(0.5));
            c.0
        };
        assert!(at(Curve::Quick) < at(Curve::Linear));
        assert!(at(Curve::Linear) < at(Curve::Slow));
    }

    #[test]
    fn fade_to_second_ends_on_the_second_colour() {
        let e = ghost(Colors::FadeToSecond, 0.0, Curve::Linear);
        let start = e.apply(Color::BLACK, 0.5, 0.5, 0.0, &keys(0.0));
        let late = e.apply(Color::BLACK, 0.5, 0.5, 0.0, &keys(0.9));
        assert_eq!(start, WHITE);
        assert!(late.0 > late.1 && late.1 == late.2, "{late:?}");
    }

    #[test]
    fn rainbow_and_random_presses_keep_their_colour() {
        for colors in [Colors::Rainbow, Colors::Random] {
            let e = ghost(colors, 2.0, Curve::Smooth);
            let a = e.apply(BASE, 0.5, 0.5, 1.2, &keys(0.2));
            let b = e.apply(BASE, 0.5, 0.5, 1.7, &keys(0.7));
            assert_eq!(a, b);
            assert_ne!(a, WHITE);
        }
        let random = ghost(Colors::Random, 2.0, Curve::Smooth);
        let mut other = keys(0.2);
        other.presses[0].seed = 2;
        assert_ne!(
            random.apply(BASE, 0.5, 0.5, 1.2, &keys(0.2)),
            random.apply(BASE, 0.5, 0.5, 1.2, &other)
        );
    }

    #[test]
    fn ripple_rings_spread_from_the_key_and_fade() {
        let ripple = |rings| Post::PressRipple {
            colors: Colors::Single,
            color: WHITE,
            second: WHITE,
            speed: 1.0,
            width: 0.05,
            rings,
            fade: 1.0,
            curve: Curve::Smooth,
        };
        let e = ripple(1.0);
        assert_ne!(e.apply(BASE, 0.65, 0.5, 0.0, &keys(0.5)), BASE);
        assert_eq!(e.apply(BASE, 0.5, 0.5, 0.0, &keys(0.5)), BASE);
        assert_eq!(e.apply(BASE, 0.65, 0.5, 0.0, &keys(1.2)), BASE);
        // A second ring trails the first.
        let inner = 0.65 - 0.05 * 2.5;
        assert_eq!(e.apply(BASE, inner, 0.5, 0.0, &keys(0.5)), BASE);
        assert_ne!(ripple(2.0).apply(BASE, inner, 0.5, 0.0, &keys(0.5)), BASE);
    }

    #[test]
    fn blends_mix_like_layers() {
        let (b, w) = (BASE, WHITE);
        assert_eq!(mix(b, w, 0.5, Blend::Normal), b.lerp(w, 0.5));
        assert_eq!(mix(b, w, 0.5, Blend::Add), Color(138, 168, 218));
        assert_eq!(mix(b, w, 1.0, Blend::Screen), w);
        assert_eq!(mix(b, w, 1.0, Blend::Multiply), b);
        assert_eq!(mix(Color::BLACK, w, 1.0, Blend::Tint), Color::BLACK);
        assert_eq!(mix(b, Color::BLACK, 1.0, Blend::Screen), b);
    }

    #[test]
    fn a_layer_applies_its_opacity_and_blend() {
        let mut layer = Layer::new(LayerEffect::Fill(Effect::Static { color: WHITE }));
        assert_eq!(layer.apply(BASE, 0.5, 0.5, 0.0, &Inputs::default()), WHITE);
        layer.opacity = 0.5;
        assert_eq!(
            layer.apply(BASE, 0.5, 0.5, 0.0, &Inputs::default()),
            BASE.lerp(WHITE, 0.5)
        );
        layer.enabled = false;
        assert!(!layer.uses_keys());
    }

    #[test]
    fn layers_read_back_either_kind_of_effect() {
        for layer in [
            Layer::new(LayerEffect::Post(ghost(Colors::Single, 0.1, Curve::Smooth))),
            Layer::new(LayerEffect::Fill(Effect::default())),
        ] {
            let json = serde_json::to_string(&layer).unwrap();
            assert_eq!(
                serde_json::from_str::<Layer>(&json).unwrap(),
                layer,
                "{json}"
            );
        }
    }

    #[test]
    fn crosshair_lights_the_chosen_lines() {
        let cross = |lines| Post::PressCross {
            colors: Colors::Single,
            color: WHITE,
            second: WHITE,
            lines,
            speed: 2.0,
            fade: 2.0,
            curve: Curve::Smooth,
            size: 1.0,
        };
        let i = keys(0.2);
        let both = cross(Lines::Both);
        assert_ne!(both.apply(BASE, 0.65, 0.5, 0.0, &i), BASE);
        assert_ne!(both.apply(BASE, 0.5, 0.65, 0.0, &i), BASE);
        assert_eq!(both.apply(BASE, 0.65, 0.65, 0.0, &i), BASE);
        assert_eq!(cross(Lines::Row).apply(BASE, 0.5, 0.65, 0.0, &i), BASE);
        assert_eq!(cross(Lines::Column).apply(BASE, 0.65, 0.5, 0.0, &i), BASE);
    }

    #[test]
    fn scanline_can_bounce() {
        let line = Post::Scanline {
            color: WHITE,
            speed: 1.0,
            width: 0.1,
            angle: 0.0,
            bounce: true,
        };
        // Halfway there at t = 2.5 and halfway back at t = 7.5.
        assert_eq!(line.apply(BASE, 0.5, 0.5, 2.5, &Inputs::default()), WHITE);
        assert_eq!(line.apply(BASE, 0.5, 0.5, 7.5, &Inputs::default()), WHITE);
        assert_eq!(line.apply(BASE, 0.9, 0.5, 2.5, &Inputs::default()), BASE);
    }

    #[test]
    fn breathe_dims_the_base() {
        let e = Post::Breathe {
            speed: 1.0,
            depth: 1.0,
        };
        assert_eq!(e.apply(BASE, 0.5, 0.5, 0.0, &Inputs::default()), BASE);
        let low = std::f32::consts::FRAC_PI_2;
        assert_eq!(
            e.apply(BASE, 0.5, 0.5, low, &Inputs::default()),
            Color::BLACK
        );
    }

    #[test]
    fn layers_cover_their_scope() {
        let board = Device::grid("kb", "Board", DeviceKind::Keyboard, [0.0; 4], 1, 1);
        let ram = Device::grid("ram", "RAM", DeviceKind::Memory, [0.0; 4], 1, 1);
        let mut layer = Layer::new(LayerEffect::Post(plain_ghost()));
        assert!(layer.covers(&board) && layer.covers(&ram));
        layer.scope = Scope::Keyboards;
        assert!(layer.covers(&board) && !layer.covers(&ram));
        layer.scope = Scope::Chosen;
        layer.devices = vec!["ram".into()];
        assert!(!layer.covers(&board) && layer.covers(&ram));
        layer.enabled = false;
        assert!(!layer.covers(&ram));
    }

    #[test]
    fn an_excluded_device_is_left_out_whatever_the_scope() {
        let board = Device::grid("kb", "Board", DeviceKind::Keyboard, [0.0; 4], 1, 1);
        let ram = Device::grid("ram", "RAM", DeviceKind::Memory, [0.0; 4], 1, 1);
        let mut layer = Layer::new(LayerEffect::Post(plain_ghost()));
        layer.exclude = vec!["kb".into()];
        assert!(!layer.covers(&board) && layer.covers(&ram));
        let saved = serde_json::to_value(&layer).unwrap();
        assert_eq!(serde_json::from_value::<Layer>(saved).unwrap().exclude, ["kb"]);
        let mut old = serde_json::to_value(Layer::new(LayerEffect::Post(plain_ghost()))).unwrap();
        old.as_object_mut().unwrap().remove("exclude");
        assert!(serde_json::from_value::<Layer>(old).unwrap().exclude.is_empty());
    }

    #[test]
    fn chosen_keys_light_only_on_keyboards() {
        let keys = Post::KeyLights {
            color: WHITE,
            keys: vec![0x41],
        };
        let board = Inputs {
            keyboards: vec![([0.0, 0.0, 1.0, 1.0], false)],
            ..Inputs::default()
        };
        let (ax, ay) = crate::key_spot(0x41, false).unwrap();
        assert_eq!(keys.render(ax, ay, 0.0, &board), (WHITE, 1.0));
        assert_eq!(keys.render(ax + 0.1, ay, 0.0, &board).1, 0.0);
        assert_eq!(keys.render(ax, ay, 0.0, &Inputs::default()).1, 0.0);
        assert!(!keys.uses_keys());
    }

    #[test]
    fn key_colours_load_without_a_map_and_light_painted_keys() {
        let v = serde_json::json!({"enabled": true, "opacity": 1, "blend": "normal", "scope": "keyboards", "effect": {"kind": "key_colours"}});
        let layer: Layer = serde_json::from_value(v).unwrap();
        assert_eq!(
            layer.effect,
            LayerEffect::Post(Post::KeyColours { map: vec![] })
        );
        let red = Color(255, 0, 0);
        let keys = Post::KeyColours {
            map: vec![(0x41, red)],
        };
        let board = Inputs {
            keyboards: vec![([0.0, 0.0, 1.0, 1.0], false)],
            ..Inputs::default()
        };
        let (ax, ay) = crate::key_spot(0x41, false).unwrap();
        assert_eq!(keys.render(ax, ay, 0.0, &board), (red, 1.0));
        assert_eq!(keys.render(ax + 0.1, ay, 0.0, &board).1, 0.0);
        let back: Post = serde_json::from_value(serde_json::to_value(&keys).unwrap()).unwrap();
        assert_eq!(back, keys);
    }

    #[test]
    fn layers_follow_their_apps() {
        let mut layer = Layer::new(LayerEffect::Post(plain_ghost()));
        let none = Apps::default();
        let game = Apps {
            running: ["game".into(), "discord".into()].into(),
            front: Some("discord".into()),
        };
        let b = Batteries::new();
        assert!(layer.live(&none, &b));
        layer.when = When::Running;
        assert!(!layer.live(&game, &b));
        layer.apps = vec!["Game.EXE".into()];
        assert!(layer.live(&game, &b) && !layer.live(&none, &b));
        layer.when = When::Front;
        assert!(!layer.live(&game, &b));
        layer.apps.push("discord".into());
        assert!(layer.live(&game, &b));
        layer.enabled = false;
        assert!(!layer.live(&game, &b));
        assert_eq!(app_name(" Game.exe "), "game");
    }

    #[test]
    fn older_layers_read_as_always() {
        let mut v = serde_json::to_value(Layer::new(LayerEffect::Post(plain_ghost()))).unwrap();
        v.as_object_mut()
            .unwrap()
            .retain(|k, _| k != "when" && k != "apps");
        let layer: Layer = serde_json::from_value(v).unwrap();
        assert_eq!((layer.when, layer.apps.len()), (When::Always, 0));
        assert_eq!((layer.battery.as_str(), layer.low), ("", 20.0));
    }

    #[test]
    fn layers_show_while_a_battery_is_low() {
        let level = |percent, charging| BatteryLevel { percent, charging };
        let mut b: Batteries = [
            ("mouse".to_string(), level(15.0, false)),
            ("pad".to_string(), level(50.0, false)),
        ]
        .into();
        let none = Apps::default();
        let mut layer = Layer::new(LayerEffect::Post(plain_ghost()));
        layer.when = When::BatteryLow;
        assert!(layer.live(&none, &b));
        layer.battery = "pad".into();
        assert!(!layer.live(&none, &b));
        layer.low = 50.0;
        assert!(layer.live(&none, &b));
        b.get_mut("pad").unwrap().charging = true;
        assert!(!layer.live(&none, &b));
        layer.battery = "gone".into();
        assert!(!layer.live(&none, &b));
        layer.battery.clear();
        layer.low = 10.0;
        assert!(!layer.live(&none, &b));
        assert!(!layer.live(&none, &Batteries::new()));
    }

    #[test]
    fn battery_conditions_round_trip_through_json() {
        let mut layer = Layer::new(LayerEffect::Post(plain_ghost()));
        layer.when = When::BatteryLow;
        layer.battery = "logitech-1".into();
        layer.low = 35.0;
        let v = serde_json::to_value(&layer).unwrap();
        assert_eq!(
            (v["when"].as_str(), v["low"].as_f64()),
            (Some("battery_low"), Some(35.0))
        );
        let back: Layer = serde_json::from_value(v).unwrap();
        assert_eq!(back, layer);
    }

    #[test]
    fn new_blends_mix_like_paint() {
        let (b, o) = (BASE, Color(50, 20, 200));
        assert_eq!(mix(b, o, 1.0, Blend::Lighten), Color(50, 40, 200));
        assert_eq!(mix(b, o, 1.0, Blend::Darken), Color(10, 20, 90));
        assert_eq!(mix(b, o, 1.0, Blend::Difference), Color(40, 20, 110));
        assert_eq!(mix(b, WHITE, 1.0, Blend::Overlay), Color(20, 80, 180));
        assert_eq!(mix(WHITE, o, 1.0, Blend::Overlay), WHITE);
        assert_eq!(mix(b, Color::BLACK, 1.0, Blend::SoftLight), Color(0, 6, 32));
        assert_eq!(mix(b, WHITE, 1.0, Blend::SoftLight), Color(20, 74, 148));
        assert_eq!(mix(b, o, 0.5, Blend::Lighten), b.lerp(Color(50, 40, 200), 0.5));
        for blend in [
            Blend::Overlay,
            Blend::Lighten,
            Blend::Darken,
            Blend::Difference,
            Blend::SoftLight,
        ] {
            assert_eq!(mix(b, o, 0.0, blend), b);
            assert_eq!(mix(b, o, f32::NAN, blend), b);
            let json = serde_json::to_value(blend).unwrap();
            assert_eq!(serde_json::from_value::<Blend>(json).unwrap(), blend);
        }
        assert_eq!(
            serde_json::to_value(Blend::SoftLight).unwrap(),
            serde_json::json!("soft_light")
        );
    }

    /// Two 4-LED strips side by side across the middle of the canvas, 1/8 apart.
    fn row() -> Leds {
        let a = Device::grid("a", "A", DeviceKind::Strip, [0.0, 0.4, 0.5, 0.2], 4, 1);
        let b = Device::grid("b", "B", DeviceKind::Strip, [0.5, 0.4, 0.5, 0.2], 4, 1);
        Leds::build([(&a, &[][..]), (&b, &[][..])].into_iter())
    }

    /// Two 4-LED strips, one near the top and one near the bottom.
    fn stack() -> Leds {
        let a = Device::grid("a", "A", DeviceKind::Strip, [0.0, 0.0, 1.0, 0.2], 4, 1);
        let b = Device::grid("b", "B", DeviceKind::Strip, [0.0, 0.8, 1.0, 0.2], 4, 1);
        Leds::build([(&a, &[][..]), (&b, &[][..])].into_iter())
    }

    fn run_at(post: &Post, sc: &mut Scratch, leds: &Leds, below: &[Color], t: f32, dt: f32) -> Vec<Color> {
        let covered: Vec<usize> = (0..leds.len()).collect();
        let inputs = Inputs::default();
        let pass = Pass { leds, covered: &covered, t, dt, inputs: &inputs };
        let mut out = vec![WHITE; 3];
        post.filter(sc, &pass, below, &mut out);
        assert_eq!(out.len(), covered.len());
        out
    }

    fn run(post: &Post, leds: &Leds, below: &[Color]) -> Vec<Color> {
        run_at(post, &mut Scratch::default(), leds, below, 0.0, 0.0)
    }

    fn grey(v: u8) -> Color {
        Color(v, v, v)
    }

    #[test]
    fn every_new_kind_is_a_filter_and_draws_nothing_alone() {
        let names = [
            "blur", "glow", "trails", "hue_shift", "saturation", "gamma_contrast", "posterize",
            "invert", "threshold", "mirror", "flip", "rotate", "vignette", "flicker", "palette_remap",
        ];
        let mut found = 0;
        for info in Post::catalog() {
            let kind = serde_json::to_value(&info.default).unwrap()["kind"].as_str().unwrap().to_string();
            let named = names.contains(&kind.as_str());
            assert_eq!(info.default.is_filter(), named, "{kind}");
            if named {
                found += 1;
                assert_eq!(info.default.render(0.5, 0.5, 1.0, &busy()), (Color::BLACK, 0.0));
                assert!(!info.default.uses_audio() && !info.default.uses_keys());
                let layer = Layer::new(LayerEffect::Post(info.default.clone()));
                let back: Layer = serde_json::from_str(&serde_json::to_string(&layer).unwrap()).unwrap();
                assert_eq!(back, layer, "{kind}");
            }
        }
        assert_eq!(found, names.len());
    }

    #[test]
    fn blur_averages_neighbours_across_devices() {
        let leds = row();
        let mut below = vec![Color::BLACK; 8];
        below[3] = grey(90);
        let out = run(&Post::Blur { radius: 0.13 }, &leds, &below);
        assert_eq!(&out[1..6], &[Color::BLACK, grey(30), grey(30), grey(30), Color::BLACK]);
        let still = run(&Post::Blur { radius: 0.05 }, &leds, &below);
        assert_eq!(still, below);
    }

    #[test]
    fn glow_spreads_only_bright_parts() {
        let leds = row();
        let mut below = vec![Color::BLACK; 8];
        below[3] = WHITE;
        let glow = Post::Glow {
            radius: 0.13,
            strength: 1.0,
            threshold: 0.5,
        };
        let out = run(&glow, &leds, &below);
        assert_eq!((out[3], out[4], out[5]), (WHITE, grey(85), Color::BLACK));
        let dim = vec![grey(50); 8];
        assert_eq!(run(&glow, &leds, &dim), dim);
    }

    #[test]
    fn trails_fade_over_frames() {
        let leds = row();
        let trails = Post::Trails { fade: 0.5 };
        let mut sc = Scratch::default();
        let mut lit = vec![Color::BLACK; 8];
        lit[0] = WHITE;
        let dark = vec![Color::BLACK; 8];
        assert_eq!(run_at(&trails, &mut sc, &leds, &lit, 0.0, 1.0 / 60.0)[0], WHITE);
        let soon = run_at(&trails, &mut sc, &leds, &dark, 0.0, 1.0 / 60.0)[0];
        assert!(soon.0 < 255 && soon.0 > 200, "{soon:?}");
        let mut last = soon;
        for _ in 0..120 {
            last = run_at(&trails, &mut sc, &leds, &dark, 0.0, 1.0 / 60.0)[0];
        }
        assert_eq!(last, Color::BLACK);
        // A brighter colour below shows at once.
        let mut half = vec![Color::BLACK; 8];
        half[0] = grey(100);
        assert_eq!(run_at(&trails, &mut sc, &leds, &half, 0.0, 1.0 / 60.0)[0], grey(100));
        // A canvas of another size starts afresh.
        let small = Leds::build(
            [(&Device::grid("c", "C", DeviceKind::Strip, [0.0; 4], 2, 1), &[][..])].into_iter(),
        );
        let out = run_at(&trails, &mut sc, &small, &[Color::BLACK; 2], 0.0, 1.0 / 60.0);
        assert_eq!(out, vec![Color::BLACK; 2]);
    }

    #[test]
    fn colour_filters_give_exact_values() {
        let leds = row();
        let one = |post: Post, c: Color| run(&post, &leds, &[c; 8])[0];
        let red = Color(255, 0, 0);
        let shift = |degrees| Post::HueShift { degrees, speed: 0.0 };
        assert_eq!(one(shift(120.0), red), Color(0, 255, 0));
        assert_eq!(one(shift(240.0), red), Color(0, 0, 255));
        let spun = run_at(&Post::HueShift { degrees: 0.0, speed: 1.0 }, &mut Scratch::default(), &leds, &[red; 8], 10.0 / 3.0, 0.0);
        assert_eq!(spun[0], Color(0, 255, 0));
        assert_eq!(one(Post::Invert, BASE), Color(245, 215, 165));
        assert_eq!(one(Post::Posterize { levels: 2.0 }, Color(100, 200, 30)), Color(0, 255, 0));
        assert_eq!(one(Post::Posterize { levels: 3.0 }, Color(100, 200, 30)), Color(128, 255, 0));
        let threshold = |keep| Post::Threshold {
            level: 0.5,
            keep,
            above: red,
            below: BASE,
        };
        assert_eq!(one(threshold(false), grey(200)), red);
        assert_eq!(one(threshold(false), grey(50)), BASE);
        assert_eq!(one(threshold(true), grey(200)), grey(200));
        assert_eq!(one(threshold(true), grey(50)), BASE);
        assert_eq!(one(Post::Saturation { amount: 1.0 }, BASE), BASE);
        let flat = one(Post::Saturation { amount: 0.0 }, BASE);
        assert!(flat.0 == flat.1 && flat.1 == flat.2, "{flat:?}");
        let gc = |gamma, contrast, brightness| Post::GammaContrast {
            gamma,
            contrast,
            brightness,
        };
        assert_eq!(one(gc(1.0, 1.0, 1.0), BASE), BASE);
        assert_eq!(one(gc(1.0, 1.0, 0.0), BASE), Color::BLACK);
        assert_eq!(one(gc(2.0, 1.0, 1.0), grey(128)), grey(64));
        assert_eq!(one(gc(1.0, 0.0, 1.0), BASE), grey(128));
        let remap = |by| Post::PaletteRemap {
            by,
            low: Color::BLACK,
            mid: red,
            high: WHITE,
        };
        assert_eq!(one(remap(RemapBy::Brightness), Color::BLACK), Color::BLACK);
        assert_eq!(one(remap(RemapBy::Brightness), WHITE), WHITE);
        assert_eq!(one(remap(RemapBy::Brightness), grey(128)), Color(255, 1, 1));
        assert_eq!(one(remap(RemapBy::Hue), Color(0, 255, 255)), red);
        assert_eq!(one(remap(RemapBy::Hue), Color(0, 128, 128)), Color(128, 0, 0));
    }

    #[test]
    fn mirror_copies_the_other_half() {
        let leds = row();
        let below: Vec<Color> = (0..8).map(|i| grey(i * 10)).collect();
        let mirror = |mode| run(&Post::Mirror { mode }, &leds, &below);
        let left: Vec<u8> = mirror(MirrorMode::LeftToRight).iter().map(|c| c.0).collect();
        assert_eq!(left, [0, 10, 20, 30, 30, 20, 10, 0]);
        let right: Vec<u8> = mirror(MirrorMode::RightToLeft).iter().map(|c| c.0).collect();
        assert_eq!(right, [70, 60, 50, 40, 40, 50, 60, 70]);
        let stack = stack();
        let below: Vec<Color> = (0..8).map(|i| grey(i * 10)).collect();
        let down: Vec<u8> = run(&Post::Mirror { mode: MirrorMode::TopToBottom }, &stack, &below).iter().map(|c| c.0).collect();
        assert_eq!(down, [0, 10, 20, 30, 0, 10, 20, 30]);
        let up: Vec<u8> = run(&Post::Mirror { mode: MirrorMode::BottomToTop }, &stack, &below).iter().map(|c| c.0).collect();
        assert_eq!(up, [40, 50, 60, 70, 40, 50, 60, 70]);
        let quad: Vec<u8> = run(&Post::Mirror { mode: MirrorMode::Quad }, &stack, &below).iter().map(|c| c.0).collect();
        assert_eq!(quad, [0, 10, 10, 0, 0, 10, 10, 0]);
    }

    #[test]
    fn flip_and_rotate_turn_the_canvas() {
        let leds = stack();
        let below: Vec<Color> = (0..8).map(|i| grey(i * 10)).collect();
        let get = |post: Post| -> Vec<u8> { run(&post, &leds, &below).iter().map(|c| c.0).collect() };
        assert_eq!(get(Post::Flip { axis: FlipAxis::Horizontal }), [30, 20, 10, 0, 70, 60, 50, 40]);
        assert_eq!(get(Post::Flip { axis: FlipAxis::Vertical }), [40, 50, 60, 70, 0, 10, 20, 30]);
        let both = get(Post::Flip { axis: FlipAxis::Both });
        assert_eq!(both, [70, 60, 50, 40, 30, 20, 10, 0]);
        assert_eq!(get(Post::Rotate { angle: 180.0, speed: 0.0 }), both);
        let still: Vec<u8> = below.iter().map(|c| c.0).collect();
        assert_eq!(get(Post::Rotate { angle: 0.0, speed: 0.0 }), still);
        assert_eq!(get(Post::Rotate { angle: 360.0, speed: 0.0 }), still);
    }

    #[test]
    fn vignette_darkens_device_or_canvas_edges() {
        let leds = row();
        let below = vec![WHITE; 8];
        let vignette = |area| Post::Vignette {
            area,
            strength: 1.0,
            size: 0.0,
        };
        let dev: Vec<u8> = run(&vignette(Extent::Device), &leds, &below).iter().map(|c| c.0).collect();
        assert_eq!(dev[0], 0);
        assert_eq!(dev[0], dev[4]);
        assert!(dev[1] > dev[0] && dev[1] == dev[2] && dev[1] == dev[5]);
        let canvas: Vec<u8> = run(&vignette(Extent::Canvas), &leds, &below).iter().map(|c| c.0).collect();
        assert_eq!((canvas[0], canvas[7]), (0, 0));
        assert!(canvas[3] > canvas[1] && canvas[3] == canvas[4] && canvas[3] > dev[3]);
        let none = Post::Vignette {
            area: Extent::Device,
            strength: 0.0,
            size: 0.4,
        };
        assert_eq!(run(&none, &leds, &below), below);
    }

    #[test]
    fn flicker_dims_without_state() {
        let leds = row();
        let below = vec![WHITE; 8];
        let flicker = |per, amount| Post::Flicker { per, amount, speed: 1.0 };
        let at = |post: &Post, t| run_at(post, &mut Scratch::default(), &leds, &below, t, 0.0);
        assert_eq!(at(&flicker(FlickerPer::Led, 0.0), 1.3), below);
        let led = flicker(FlickerPer::Led, 1.0);
        let frames: Vec<Vec<Color>> = (0..20).map(|i| at(&led, i as f32 * 0.37)).collect();
        assert!(frames.iter().flatten().all(|c| c.0 == c.1 && c.1 == c.2));
        assert!(frames.iter().flatten().any(|c| c.0 < 200));
        assert!(frames.iter().any(|f| f.iter().any(|c| c != &f[0])));
        assert_eq!(at(&led, 2.2), at(&led, 2.2));
        let whole = flicker(FlickerPer::Canvas, 1.0);
        for i in 0..20 {
            let f = at(&whole, i as f32 * 0.37);
            assert!(f.iter().all(|c| *c == f[0]));
        }
    }

    #[test]
    fn filters_survive_odd_values() {
        let leds = row();
        let below: Vec<Color> = (0..8).map(|i| grey(i * 30)).collect();
        let empty = Leds::default();
        for info in Post::catalog().into_iter().filter(|i| i.default.is_filter()) {
            for v in [0.0, -1.0, 1.0e30, -1.0e30] {
                let mut json = serde_json::to_value(&info.default).unwrap();
                for p in &info.params {
                    if matches!(p.control, Control::Range { .. }) {
                        json[p.name.as_ref()] = serde_json::json!(v);
                    }
                }
                let e: Post = serde_json::from_value(json).unwrap();
                let mut sc = Scratch::default();
                for t in [0.0, f32::NAN, f32::INFINITY, 1.0e30] {
                    run_at(&e, &mut sc, &leds, &below, t, 0.016);
                    run_at(&e, &mut sc, &empty, &[], t, 0.016);
                }
            }
        }
        let n = f32::NAN;
        for e in [
            Post::Blur { radius: n },
            Post::Glow { radius: n, strength: n, threshold: n },
            Post::Trails { fade: n },
            Post::HueShift { degrees: n, speed: n },
            Post::Saturation { amount: n },
            Post::GammaContrast { gamma: n, contrast: n, brightness: n },
            Post::Posterize { levels: n },
            Post::Threshold { level: n, keep: false, above: WHITE, below: BASE },
            Post::Rotate { angle: n, speed: n },
            Post::Vignette { area: Extent::Canvas, strength: n, size: n },
            Post::Flicker { per: FlickerPer::Led, amount: n, speed: n },
        ] {
            let mut sc = Scratch::default();
            run_at(&e, &mut sc, &leds, &below, 1.0, n);
            run_at(&e, &mut sc, &leds, &below, n, 0.0);
        }
    }

    #[test]
    fn odd_values_never_panic() {
        let inputs = busy();
        for info in Post::catalog() {
            for v in [f32::NAN, f32::INFINITY, -1.0, 1.0e30] {
                info.default.apply(BASE, v, v, v, &inputs);
                let mut json = serde_json::to_value(&info.default).unwrap();
                for p in &info.params {
                    if matches!(p.control, Control::Range { .. }) {
                        json[p.name.as_ref()] = serde_json::json!(if v.is_finite() { v } else { 1.0e30 });
                    }
                }
                let e: Post = serde_json::from_value(json).unwrap();
                e.apply(BASE, 0.5, 0.5, 1.0, &inputs);
            }
        }
    }
}

#[cfg(test)]
mod moves {
    use super::moved;

    #[test]
    fn layers_follow_moves_and_removals() {
        assert_eq!(moved(2, 2, None), None);
        assert_eq!(moved(3, 1, None), Some(2));
        assert_eq!(moved(0, 1, None), Some(0));
        assert_eq!(moved(0, 0, Some(2)), Some(2));
        assert_eq!(moved(1, 0, Some(2)), Some(0));
        assert_eq!(moved(2, 0, Some(2)), Some(1));
        assert_eq!(moved(3, 0, Some(2)), Some(3));
        assert_eq!(moved(1, 3, Some(0)), Some(2));
    }
}
