use crate::{AUDIO_BANDS, Color, Inputs};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::f32::consts::{PI, TAU};

/// Text that is fixed for built-in effects and owned for custom ones.
pub type Text = Cow<'static, str>;

/// A pure function of canvas position, time and inputs, so it flows across devices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Effect {
    /// Black, for a post effect on its own.
    None,
    Static {
        color: Color,
    },
    Breathing {
        color: Color,
        speed: f32,
    },
    Cycle {
        speed: f32,
    },
    Rainbow {
        speed: f32,
        scale: f32,
        angle: f32,
    },
    Gradient {
        from: Color,
        to: Color,
        speed: f32,
        scale: f32,
    },
    Wave {
        color: Color,
        background: Color,
        speed: f32,
        width: f32,
        angle: f32,
    },
    Comet {
        color: Color,
        background: Color,
        speed: f32,
        length: f32,
        angle: f32,
    },
    Sparkle {
        color: Color,
        background: Color,
        speed: f32,
        density: f32,
    },
    Plasma {
        speed: f32,
        scale: f32,
    },
    Fire {
        speed: f32,
        intensity: f32,
    },
    Ripple {
        color: Color,
        background: Color,
        speed: f32,
        width: f32,
        rings: f32,
    },
    RadialRainbow {
        speed: f32,
        repeats: f32,
        twist: f32,
    },
    ColorShift {
        first: Color,
        second: Color,
        third: Color,
        use_third: bool,
        speed: f32,
    },
    AudioSpectrum {
        color: Color,
        rainbow: bool,
        sensitivity: f32,
    },
    AudioPulse {
        color: Color,
        sensitivity: f32,
        floor: f32,
    },
    ScreenAmbience {
        saturation: f32,
        brightness: f32,
    },
    Temperature {
        sensor: String,
        stops: Vec<Stop>,
    },
    Battery {
        /// A battery's key, or empty for the lowest one.
        device: String,
        stops: Vec<Stop>,
        charging: bool,
        charging_color: Color,
    },
    Snowfall(Particles),
    Rain(Particles),
    Embers(Particles),
    Fireflies(Particles),
    Meteors(Particles),
    Bubbles(Particles),
    Clouds {
        first: Color,
        second: Color,
        rainbow: bool,
        scale: f32,
        speed: f32,
    },
    Aurora {
        first: Color,
        second: Color,
        speed: f32,
        scale: f32,
    },
    LavaLamp {
        first: Color,
        second: Color,
        speed: f32,
        size: f32,
    },
    Starfield {
        color: Color,
        background: Color,
        density: f32,
        speed: f32,
    },
    Matrix {
        color: Color,
        background: Color,
        speed: f32,
        length: f32,
    },
    Marquee {
        text: String,
        color: Color,
        background: Color,
        speed: f32,
    },
    Checker {
        first: Color,
        second: Color,
        mode: Pattern,
        size: f32,
        angle: f32,
        speed: f32,
    },
    Spiral {
        first: Color,
        second: Color,
        rainbow: bool,
        arms: f32,
        twist: f32,
        speed: f32,
    },
    Heartbeat {
        color: Color,
        background: Color,
        bpm: f32,
    },
    Strobe {
        mode: Flash,
        first: Color,
        second: Color,
        rate: f32,
    },
    Daylight {
        /// Run through a day every `cycle_minutes` instead of following the clock.
        demo: bool,
        cycle_minutes: f32,
    },
    /// An effect written in the effect language, by its saved name.
    Custom {
        name: String,
        #[serde(flatten)]
        params: serde_json::Map<String, serde_json::Value>,
    },
}

/// How particles look and move. The effect kind says what they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Particles {
    pub colors: crate::Colors,
    pub color: Color,
    pub second: Color,
    /// Behind the particles; see-through when used as a layer.
    pub background: Color,
    /// Share of the most particles at once, 0..=1.
    pub density: f32,
    pub min_speed: f32,
    pub max_speed: f32,
    pub size: f32,
    /// Sideways push, negative to the left.
    pub drift: f32,
    pub wobble: f32,
    /// Particles pile up on the lowest LEDs.
    #[serde(default)]
    pub settle: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pattern {
    #[default]
    Checker,
    Stripes,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flash {
    /// The halves take turns in their own colour.
    #[default]
    Police,
    /// The whole canvas flashes white.
    Strobe,
}

/// The longest marquee text.
pub const MARQUEE_MAX: usize = 32;

/// A colour shown at a point: °C for Temperature, percent for Battery.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub temp: f32,
    pub color: Color,
}

/// The colour at `temp` on the gradient through `stops`, held at the ends. Black without stops.
pub fn stop_color(stops: &[Stop], temp: f32) -> Color {
    let mut sorted: Vec<Stop> = stops.iter().copied().filter(|s| s.temp.is_finite()).collect();
    sorted.sort_by(|a, b| a.temp.total_cmp(&b.temp));
    let (Some(first), Some(last)) = (sorted.first(), sorted.last()) else {
        return Color::BLACK;
    };
    if temp.is_nan() || temp <= first.temp {
        return first.color;
    }
    if temp >= last.temp {
        return last.color;
    }
    let i = sorted.partition_point(|s| s.temp <= temp);
    let (a, b) = (sorted[i - 1], sorted[i]);
    a.color.lerp(b.color, (temp - a.temp) / (b.temp - a.temp))
}

/// How the UI edits one parameter.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Control {
    Range {
        min: f32,
        max: f32,
        step: f32,
    },
    Color,
    Toggle,
    Choice {
        options: Vec<Text>,
    },
    /// A set of keyboard keys.
    Keys,
    /// A colour for each of some keyboard keys.
    KeyColours,
    /// The id of a temperature sensor.
    Sensor,
    /// A battery's key, empty for the lowest.
    Battery,
    /// A list of `Stop`s from 0 to `max`.
    Stops {
        unit: &'static str,
        max: f32,
    },
    /// A line of text up to `max` characters.
    Text {
        max: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ParamInfo {
    /// Field name in the serialised effect.
    pub name: Text,
    pub label: Text,
    pub control: Control,
}

/// One catalogue entry. The UI builds its controls from these.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EffectInfo {
    pub label: Text,
    pub default: Effect,
    pub params: Vec<ParamInfo>,
}

const ORANGE: Color = Color(255, 106, 0);
const VIOLET: Color = Color(150, 60, 255);
const CYAN: Color = Color(0, 200, 255);
const NAVY: Color = Color(0, 12, 40);
const WHITE: Color = Color(255, 255, 255);
const GREEN: Color = Color(0, 200, 80);
const RED: Color = Color(255, 0, 0);
const YELLOW: Color = Color(255, 210, 0);
const BLUE: Color = Color(0, 120, 255);
const TEAL: Color = Color(0, 200, 170);
const AURORA: Color = Color(40, 255, 120);
const NIGHT: Color = Color(0, 4, 14);

pub(crate) fn range(
    name: &'static str,
    label: &'static str,
    min: f32,
    max: f32,
    step: f32,
) -> ParamInfo {
    ParamInfo {
        name: name.into(),
        label: label.into(),
        control: Control::Range { min, max, step },
    }
}

pub(crate) fn color(name: &'static str, label: &'static str) -> ParamInfo {
    ParamInfo {
        name: name.into(),
        label: label.into(),
        control: Control::Color,
    }
}

pub(crate) fn toggle(name: &'static str, label: &'static str) -> ParamInfo {
    ParamInfo {
        name: name.into(),
        label: label.into(),
        control: Control::Toggle,
    }
}

pub(crate) fn choice(name: &'static str, label: &'static str, options: &[&'static str]) -> ParamInfo {
    ParamInfo {
        name: name.into(),
        label: label.into(),
        control: Control::Choice {
            options: options.iter().map(|&o| Text::from(o)).collect(),
        },
    }
}

pub(crate) fn smooth(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Distance along the direction `angle` (degrees).
pub(crate) fn along(x: f32, y: f32, angle: f32) -> f32 {
    let a = angle.to_radians();
    x * a.cos() + y * a.sin()
}

/// 1 in the middle of a repeating band `width` wide (as a share of the period), 0 outside it.
pub(crate) fn band(phase: f32, width: f32) -> f32 {
    let dist = (phase.rem_euclid(1.0) - 0.5).abs();
    smooth((1.0 - dist / (width * 0.5).max(1e-3)).clamp(0.0, 1.0))
}

/// Repeatable pseudo-random value in 0..1.
pub(crate) fn hash(x: i32, y: i32, n: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA6B)
        ^ (n as u32).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1 << 24) as f32
}

/// Smooth value noise in 0..1.
fn noise(x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - x0), smooth(y - y0));
    let (xi, yi) = (x0 as i32, y0 as i32);
    let row = |yi: i32| mix(hash(xi, yi, 0), hash(xi.wrapping_add(1), yi, 0), fx);
    mix(row(yi), row(yi.wrapping_add(1)), fy)
}

/// Three octaves of value noise, about 0..1.
fn fbm(x: f32, y: f32) -> f32 {
    0.5 * noise(x, y) + 0.3 * noise(x * 2.1 + 5.2, y * 2.1 + 1.3) + 0.2 * noise(x * 4.3 + 9.1, y * 4.3 + 3.7)
}

/// A 3x5 glyph, rows top to bottom, three bits each with the left column highest.
fn glyph(c: char) -> u16 {
    let g = |r: [u16; 5]| r[0] << 12 | r[1] << 9 | r[2] << 6 | r[3] << 3 | r[4];
    match c.to_ascii_uppercase() {
        'A' => g([0b010, 0b101, 0b111, 0b101, 0b101]),
        'B' => g([0b110, 0b101, 0b110, 0b101, 0b110]),
        'C' => g([0b011, 0b100, 0b100, 0b100, 0b011]),
        'D' => g([0b110, 0b101, 0b101, 0b101, 0b110]),
        'E' => g([0b111, 0b100, 0b110, 0b100, 0b111]),
        'F' => g([0b111, 0b100, 0b110, 0b100, 0b100]),
        'G' => g([0b011, 0b100, 0b101, 0b101, 0b011]),
        'H' => g([0b101, 0b101, 0b111, 0b101, 0b101]),
        'I' => g([0b111, 0b010, 0b010, 0b010, 0b111]),
        'J' => g([0b001, 0b001, 0b001, 0b101, 0b010]),
        'K' => g([0b101, 0b101, 0b110, 0b101, 0b101]),
        'L' => g([0b100, 0b100, 0b100, 0b100, 0b111]),
        'M' => g([0b101, 0b111, 0b111, 0b101, 0b101]),
        'N' => g([0b110, 0b101, 0b101, 0b101, 0b101]),
        'O' => g([0b010, 0b101, 0b101, 0b101, 0b010]),
        'P' => g([0b110, 0b101, 0b110, 0b100, 0b100]),
        'Q' => g([0b010, 0b101, 0b101, 0b110, 0b011]),
        'R' => g([0b110, 0b101, 0b110, 0b101, 0b101]),
        'S' => g([0b011, 0b100, 0b010, 0b001, 0b110]),
        'T' => g([0b111, 0b010, 0b010, 0b010, 0b010]),
        'U' => g([0b101, 0b101, 0b101, 0b101, 0b111]),
        'V' => g([0b101, 0b101, 0b101, 0b101, 0b010]),
        'W' => g([0b101, 0b101, 0b111, 0b111, 0b101]),
        'X' => g([0b101, 0b101, 0b010, 0b101, 0b101]),
        'Y' => g([0b101, 0b101, 0b010, 0b010, 0b010]),
        'Z' => g([0b111, 0b001, 0b010, 0b100, 0b111]),
        '0' => g([0b111, 0b101, 0b101, 0b101, 0b111]),
        '1' => g([0b010, 0b110, 0b010, 0b010, 0b111]),
        '2' => g([0b110, 0b001, 0b010, 0b100, 0b111]),
        '3' => g([0b110, 0b001, 0b010, 0b001, 0b110]),
        '4' => g([0b101, 0b101, 0b111, 0b001, 0b001]),
        '5' => g([0b111, 0b100, 0b110, 0b001, 0b110]),
        '6' => g([0b011, 0b100, 0b111, 0b101, 0b111]),
        '7' => g([0b111, 0b001, 0b010, 0b010, 0b010]),
        '8' => g([0b111, 0b101, 0b111, 0b101, 0b111]),
        '9' => g([0b111, 0b101, 0b111, 0b001, 0b110]),
        '.' => g([0b000, 0b000, 0b000, 0b000, 0b010]),
        ',' => g([0b000, 0b000, 0b000, 0b010, 0b100]),
        '!' => g([0b010, 0b010, 0b010, 0b000, 0b010]),
        '?' => g([0b110, 0b001, 0b010, 0b000, 0b010]),
        '-' => g([0b000, 0b000, 0b111, 0b000, 0b000]),
        '_' => g([0b000, 0b000, 0b000, 0b000, 0b111]),
        ':' => g([0b000, 0b010, 0b000, 0b010, 0b000]),
        '\'' => g([0b010, 0b010, 0b000, 0b000, 0b000]),
        '"' => g([0b101, 0b101, 0b000, 0b000, 0b000]),
        '/' => g([0b001, 0b001, 0b010, 0b100, 0b100]),
        '+' => g([0b000, 0b010, 0b111, 0b010, 0b000]),
        '=' => g([0b000, 0b111, 0b000, 0b111, 0b000]),
        '(' => g([0b001, 0b010, 0b010, 0b010, 0b001]),
        ')' => g([0b100, 0b010, 0b010, 0b010, 0b100]),
        '<' => g([0b001, 0b010, 0b100, 0b010, 0b001]),
        '>' => g([0b100, 0b010, 0b001, 0b010, 0b100]),
        '#' => g([0b101, 0b111, 0b101, 0b111, 0b101]),
        '%' => g([0b101, 0b001, 0b010, 0b100, 0b101]),
        '*' => g([0b101, 0b010, 0b101, 0b000, 0b000]),
        _ => 0,
    }
}

/// Sky colours through the day: hour, top of the canvas, horizon.
const SKY: [(f32, Color, Color); 11] = [
    (0.0, Color(2, 4, 22), Color(6, 10, 40)),
    (4.5, Color(4, 6, 30), Color(14, 12, 46)),
    (5.5, Color(30, 20, 80), Color(120, 50, 70)),
    (6.5, Color(90, 90, 170), Color(255, 110, 40)),
    (8.0, Color(110, 170, 255), Color(255, 200, 140)),
    (12.0, Color(90, 170, 255), Color(200, 230, 255)),
    (16.5, Color(100, 170, 255), Color(255, 220, 170)),
    (18.5, Color(90, 80, 170), Color(255, 110, 30)),
    (19.5, Color(40, 20, 80), Color(150, 40, 70)),
    (21.0, Color(4, 6, 30), Color(12, 12, 44)),
    (24.0, Color(2, 4, 22), Color(6, 10, 40)),
];

/// The sky at `hour` and height `y`.
fn sky(hour: f32, y: f32) -> Color {
    let h = if hour.is_finite() { hour.rem_euclid(24.0) } else { 0.0 };
    let i = SKY.iter().rposition(|s| s.0 <= h).unwrap_or(0).min(SKY.len() - 2);
    let (a, b) = (SKY[i], SKY[i + 1]);
    let k = smooth(((h - a.0) / (b.0 - a.0)).clamp(0.0, 1.0));
    let y = if y.is_finite() { y.clamp(0.0, 1.0) } else { 0.5 };
    a.1.lerp(b.1, k).lerp(a.2.lerp(b.2, k), y)
}

/// Lub-dub: a strong beat then a softer one, at phase 0..1 of a beat.
fn heartbeat(p: f32) -> f32 {
    let bump = |at: f32, w: f32| (-((p - at) / w).powi(2)).exp();
    (bump(0.06, 0.04) + 0.7 * bump(0.28, 0.045)).min(1.0)
}

/// Black through red and yellow to white.
fn heat_color(heat: f32) -> Color {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    Color(ch(heat * 3.0), ch(heat * 3.0 - 1.0), ch(heat * 3.0 - 2.0))
}

impl Default for Effect {
    fn default() -> Self {
        Effect::Rainbow {
            speed: 1.0,
            scale: 1.0,
            angle: 0.0,
        }
    }
}

impl Effect {
    pub fn catalog() -> Vec<EffectInfo> {
        let speed = || range("speed", "Speed", 0.0, 5.0, 0.05);
        let scale = || range("scale", "Scale", 0.2, 4.0, 0.05);
        let angle = || range("angle", "Angle", 0.0, 360.0, 1.0);
        let width = || range("width", "Width", 0.05, 1.0, 0.05);
        let sensitivity = || range("sensitivity", "Sensitivity", 0.2, 5.0, 0.05);
        let main = || color("color", "Colour");
        let background = || color("background", "Background");
        let background_named = |name: &'static str| color(name, "Background");
        let first = || color("first", "First colour");
        let second = || color("second", "Second colour");
        let particles = || {
            vec![
                choice("colors", "Colours", &["single", "random", "fade_to_second"]),
                main(),
                second(),
                background(),
                range("density", "Density", 0.0, 1.0, 0.05),
                range("min_speed", "Minimum speed", 0.0, 3.0, 0.01),
                range("max_speed", "Maximum speed", 0.0, 3.0, 0.01),
                range("size", "Size", 0.005, 0.2, 0.005),
                range("drift", "Wind", -1.0, 1.0, 0.05),
                range("wobble", "Wobble", 0.0, 1.0, 0.05),
                toggle("settle", "Settle at the bottom"),
            ]
        };
        use crate::Colors::{FadeToSecond, Single};
        vec![
            EffectInfo {
                label: "None".into(),
                default: Effect::None,
                params: vec![],
            },
            EffectInfo {
                label: "Rainbow wave".into(),
                default: Effect::default(),
                params: vec![speed(), scale(), angle()],
            },
            EffectInfo {
                label: "Gradient".into(),
                default: Effect::Gradient {
                    from: ORANGE,
                    to: VIOLET,
                    speed: 1.0,
                    scale: 1.0,
                },
                params: vec![color("from", "From"), color("to", "To"), speed(), scale()],
            },
            EffectInfo {
                label: "Spectrum cycle".into(),
                default: Effect::Cycle { speed: 1.0 },
                params: vec![speed()],
            },
            EffectInfo {
                label: "Breathing".into(),
                default: Effect::Breathing {
                    color: ORANGE,
                    speed: 1.0,
                },
                params: vec![main(), speed()],
            },
            EffectInfo {
                label: "Static".into(),
                default: Effect::Static { color: ORANGE },
                params: vec![main()],
            },
            EffectInfo {
                label: "Wave".into(),
                default: Effect::Wave {
                    color: CYAN,
                    background: NAVY,
                    speed: 1.0,
                    width: 0.4,
                    angle: 0.0,
                },
                params: vec![main(), background(), speed(), width(), angle()],
            },
            EffectInfo {
                label: "Comet".into(),
                default: Effect::Comet {
                    color: ORANGE,
                    background: Color::BLACK,
                    speed: 1.0,
                    length: 0.5,
                    angle: 0.0,
                },
                params: vec![
                    main(),
                    background(),
                    speed(),
                    range("length", "Tail length", 0.05, 1.0, 0.05),
                    angle(),
                ],
            },
            EffectInfo {
                label: "Sparkle".into(),
                default: Effect::Sparkle {
                    color: WHITE,
                    background: NAVY,
                    speed: 1.0,
                    density: 0.3,
                },
                params: vec![
                    main(),
                    background(),
                    speed(),
                    range("density", "Density", 0.0, 1.0, 0.05),
                ],
            },
            EffectInfo {
                label: "Plasma".into(),
                default: Effect::Plasma {
                    speed: 1.0,
                    scale: 1.0,
                },
                params: vec![speed(), scale()],
            },
            EffectInfo {
                label: "Fire".into(),
                default: Effect::Fire {
                    speed: 1.0,
                    intensity: 1.0,
                },
                params: vec![speed(), range("intensity", "Intensity", 0.2, 2.0, 0.05)],
            },
            EffectInfo {
                label: "Ripple".into(),
                default: Effect::Ripple {
                    color: CYAN,
                    background: NAVY,
                    speed: 1.0,
                    width: 0.4,
                    rings: 3.0,
                },
                params: vec![
                    main(),
                    background(),
                    speed(),
                    width(),
                    range("rings", "Rings", 1.0, 8.0, 0.5),
                ],
            },
            EffectInfo {
                label: "Radial rainbow".into(),
                default: Effect::RadialRainbow {
                    speed: 1.0,
                    repeats: 1.0,
                    twist: 0.0,
                },
                params: vec![
                    speed(),
                    range("repeats", "Repeats", 1.0, 6.0, 1.0),
                    range("twist", "Twist", 0.0, 4.0, 0.1),
                ],
            },
            EffectInfo {
                label: "Colour shift".into(),
                default: Effect::ColorShift {
                    first: ORANGE,
                    second: VIOLET,
                    third: CYAN,
                    use_third: true,
                    speed: 1.0,
                },
                params: vec![
                    color("first", "First colour"),
                    color("second", "Second colour"),
                    color("third", "Third colour"),
                    toggle("use_third", "Use third colour"),
                    speed(),
                ],
            },
            EffectInfo {
                label: "Audio spectrum".into(),
                default: Effect::AudioSpectrum {
                    color: ORANGE,
                    rainbow: true,
                    sensitivity: 1.0,
                },
                params: vec![
                    toggle("rainbow", "Colour by band"),
                    color("color", "Bar colour"),
                    sensitivity(),
                ],
            },
            EffectInfo {
                label: "Audio pulse".into(),
                default: Effect::AudioPulse {
                    color: ORANGE,
                    sensitivity: 1.0,
                    floor: 0.1,
                },
                params: vec![
                    main(),
                    sensitivity(),
                    range("floor", "Idle brightness", 0.0, 1.0, 0.05),
                ],
            },
            EffectInfo {
                label: "Screen ambience".into(),
                default: Effect::ScreenAmbience {
                    saturation: 1.0,
                    brightness: 1.0,
                },
                params: vec![
                    range("saturation", "Saturation", 0.0, 3.0, 0.05),
                    range("brightness", "Brightness", 0.2, 3.0, 0.05),
                ],
            },
            EffectInfo {
                label: "Temperature".into(),
                default: Effect::Temperature {
                    sensor: "cpu/package".into(),
                    stops: [(40.0, CYAN), (60.0, GREEN), (75.0, ORANGE), (85.0, RED)]
                        .map(|(temp, color)| Stop { temp, color })
                        .to_vec(),
                },
                params: vec![
                    ParamInfo {
                        name: "sensor".into(),
                        label: "Sensor".into(),
                        control: Control::Sensor,
                    },
                    ParamInfo {
                        name: "stops".into(),
                        label: "Stages".into(),
                        control: Control::Stops {
                            unit: "°C",
                            max: 150.0,
                        },
                    },
                ],
            },
            EffectInfo {
                label: "Battery".into(),
                default: Effect::Battery {
                    device: String::new(),
                    stops: [(10.0, RED), (30.0, ORANGE), (60.0, YELLOW), (100.0, GREEN)]
                        .map(|(temp, color)| Stop { temp, color })
                        .to_vec(),
                    charging: false,
                    charging_color: BLUE,
                },
                params: vec![
                    ParamInfo {
                        name: "device".into(),
                        label: "Device".into(),
                        control: Control::Battery,
                    },
                    ParamInfo {
                        name: "stops".into(),
                        label: "Stages".into(),
                        control: Control::Stops {
                            unit: "%",
                            max: 100.0,
                        },
                    },
                    toggle("charging", "Show charging colour"),
                    color("charging_color", "Charging colour"),
                ],
            },
            EffectInfo {
                label: "Snowfall".into(),
                default: Effect::Snowfall(Particles {
                    colors: Single,
                    color: Color(240, 245, 255),
                    second: CYAN,
                    background: Color(0, 6, 24),
                    density: 0.6,
                    min_speed: 0.06,
                    max_speed: 0.16,
                    size: 0.02,
                    drift: 0.05,
                    wobble: 0.5,
                    settle: true,
                }),
                params: particles(),
            },
            EffectInfo {
                label: "Rain".into(),
                default: Effect::Rain(Particles {
                    colors: Single,
                    color: Color(120, 170, 255),
                    second: BLUE,
                    background: Color(0, 2, 10),
                    density: 0.7,
                    min_speed: 0.9,
                    max_speed: 1.5,
                    size: 0.012,
                    drift: 0.1,
                    wobble: 0.0,
                    settle: true,
                }),
                params: particles(),
            },
            EffectInfo {
                label: "Embers".into(),
                default: Effect::Embers(Particles {
                    colors: FadeToSecond,
                    color: Color(255, 150, 30),
                    second: Color(200, 20, 0),
                    background: Color::BLACK,
                    density: 0.6,
                    min_speed: 0.08,
                    max_speed: 0.25,
                    size: 0.02,
                    drift: 0.0,
                    wobble: 0.5,
                    settle: false,
                }),
                params: particles(),
            },
            EffectInfo {
                label: "Fireflies".into(),
                default: Effect::Fireflies(Particles {
                    colors: Single,
                    color: Color(190, 255, 60),
                    second: YELLOW,
                    background: Color(0, 6, 2),
                    density: 0.5,
                    min_speed: 0.03,
                    max_speed: 0.08,
                    size: 0.03,
                    drift: 0.0,
                    wobble: 0.3,
                    settle: false,
                }),
                params: particles(),
            },
            EffectInfo {
                label: "Meteors".into(),
                default: Effect::Meteors(Particles {
                    colors: Single,
                    color: Color(200, 220, 255),
                    second: VIOLET,
                    background: Color(0, 0, 8),
                    density: 0.5,
                    min_speed: 0.8,
                    max_speed: 1.4,
                    size: 0.012,
                    drift: 0.5,
                    wobble: 0.0,
                    settle: false,
                }),
                params: particles(),
            },
            EffectInfo {
                label: "Bubbles".into(),
                default: Effect::Bubbles(Particles {
                    colors: Single,
                    color: CYAN,
                    second: VIOLET,
                    background: Color(0, 10, 30),
                    density: 0.5,
                    min_speed: 0.08,
                    max_speed: 0.2,
                    size: 0.05,
                    drift: 0.0,
                    wobble: 0.6,
                    settle: false,
                }),
                params: particles(),
            },
            EffectInfo {
                label: "Clouds".into(),
                default: Effect::Clouds {
                    first: Color(10, 30, 90),
                    second: Color(200, 220, 255),
                    rainbow: false,
                    scale: 1.0,
                    speed: 1.0,
                },
                params: vec![first(), second(), toggle("rainbow", "Rainbow"), scale(), speed()],
            },
            EffectInfo {
                label: "Aurora".into(),
                default: Effect::Aurora {
                    first: AURORA,
                    second: VIOLET,
                    speed: 1.0,
                    scale: 1.0,
                },
                params: vec![
                    color("first", "Lower colour"),
                    color("second", "Upper colour"),
                    speed(),
                    scale(),
                ],
            },
            EffectInfo {
                label: "Lava lamp".into(),
                default: Effect::LavaLamp {
                    first: ORANGE,
                    second: Color(60, 0, 40),
                    speed: 1.0,
                    size: 0.18,
                },
                params: vec![
                    color("first", "Blob colour"),
                    background_named("second"),
                    speed(),
                    range("size", "Blob size", 0.05, 0.5, 0.01),
                ],
            },
            EffectInfo {
                label: "Starfield".into(),
                default: Effect::Starfield {
                    color: WHITE,
                    background: Color(0, 2, 12),
                    density: 0.25,
                    speed: 1.0,
                },
                params: vec![
                    main(),
                    background(),
                    range("density", "Density", 0.0, 1.0, 0.05),
                    speed(),
                ],
            },
            EffectInfo {
                label: "Matrix rain".into(),
                default: Effect::Matrix {
                    color: Color(0, 255, 70),
                    background: Color::BLACK,
                    speed: 1.0,
                    length: 0.4,
                },
                params: vec![
                    main(),
                    background(),
                    speed(),
                    range("length", "Tail length", 0.05, 1.0, 0.05),
                ],
            },
            EffectInfo {
                label: "Marquee".into(),
                default: Effect::Marquee {
                    text: "FOXDEN".into(),
                    color: ORANGE,
                    background: Color::BLACK,
                    speed: 1.0,
                },
                params: vec![
                    ParamInfo {
                        name: "text".into(),
                        label: "Text".into(),
                        control: Control::Text { max: MARQUEE_MAX },
                    },
                    main(),
                    background(),
                    speed(),
                ],
            },
            EffectInfo {
                label: "Checker".into(),
                default: Effect::Checker {
                    first: ORANGE,
                    second: Color::BLACK,
                    mode: Pattern::Checker,
                    size: 0.1,
                    angle: 0.0,
                    speed: 0.0,
                },
                params: vec![
                    first(),
                    second(),
                    choice("mode", "Pattern", &["checker", "stripes"]),
                    range("size", "Size", 0.02, 0.5, 0.01),
                    angle(),
                    speed(),
                ],
            },
            EffectInfo {
                label: "Spiral".into(),
                default: Effect::Spiral {
                    first: CYAN,
                    second: VIOLET,
                    rainbow: true,
                    arms: 3.0,
                    twist: 2.0,
                    speed: 1.0,
                },
                params: vec![
                    first(),
                    second(),
                    toggle("rainbow", "Rainbow"),
                    range("arms", "Arms", 1.0, 8.0, 1.0),
                    range("twist", "Twist", -8.0, 8.0, 0.1),
                    speed(),
                ],
            },
            EffectInfo {
                label: "Heartbeat".into(),
                default: Effect::Heartbeat {
                    color: RED,
                    background: Color(20, 0, 0),
                    bpm: 70.0,
                },
                params: vec![
                    main(),
                    background(),
                    range("bpm", "Beats per minute", 30.0, 200.0, 1.0),
                ],
            },
            EffectInfo {
                label: "Strobe".into(),
                default: Effect::Strobe {
                    mode: Flash::Police,
                    first: RED,
                    second: BLUE,
                    rate: 1.5,
                },
                params: vec![
                    choice("mode", "Mode", &["police", "strobe"]),
                    first(),
                    second(),
                    range("rate", "Flashes per second", 0.2, 10.0, 0.1),
                ],
            },
            EffectInfo {
                label: "Daylight".into(),
                default: Effect::Daylight {
                    demo: false,
                    cycle_minutes: 2.0,
                },
                params: vec![
                    toggle("demo", "Run through a day"),
                    range("cycle_minutes", "Minutes per day", 0.5, 60.0, 0.5),
                ],
            },
        ]
    }

    /// True when the effect reads `Inputs::audio`.
    pub fn uses_audio(&self) -> bool {
        matches!(
            self,
            Effect::AudioSpectrum { .. } | Effect::AudioPulse { .. }
        )
    }

    /// True when the effect reads `Inputs::screen`.
    pub fn uses_screen(&self) -> bool {
        matches!(self, Effect::ScreenAmbience { .. })
    }

    /// The particles of a particle effect.
    pub fn particles(&self) -> Option<(crate::particles::Style, &Particles)> {
        use crate::particles::Style;
        Some(match self {
            Effect::Snowfall(p) => (Style::Snow, p),
            Effect::Rain(p) => (Style::Rain, p),
            Effect::Embers(p) => (Style::Embers, p),
            Effect::Fireflies(p) => (Style::Fireflies, p),
            Effect::Meteors(p) => (Style::Meteors, p),
            Effect::Bubbles(p) => (Style::Bubbles, p),
            _ => return None,
        })
    }

    /// Draws the LEDs of `pass` into `out`, one colour and coverage each. Effects that keep
    /// nothing between frames are drawn fully; particles leave the background out on a layer.
    pub fn draw(
        &self,
        scratch: &mut crate::Scratch,
        pass: &crate::Pass,
        layer: bool,
        out: &mut Vec<(Color, f32)>,
    ) {
        out.clear();
        if let Some((style, p)) = self.particles() {
            crate::particles::draw(style, p, scratch, pass, out);
            if !layer {
                for o in out.iter_mut() {
                    *o = (p.background.lerp(o.0, o.1), 1.0);
                }
            }
            return;
        }
        out.extend(pass.covered.iter().map(|&i| {
            let (x, y) = pass.leds.pos[i];
            (self.sample(x, y, pass.t, pass.inputs), 1.0)
        }));
    }

    /// `x`, `y` in 0..=1 on the canvas (`y` = 1 is the bottom), `t` in seconds.
    pub fn sample(&self, x: f32, y: f32, t: f32, inputs: &Inputs) -> Color {
        if let Some((_, p)) = self.particles() {
            return p.background;
        }
        match *self {
            Effect::Snowfall(_)
            | Effect::Rain(_)
            | Effect::Embers(_)
            | Effect::Fireflies(_)
            | Effect::Meteors(_)
            | Effect::Bubbles(_)
            | Effect::Custom { .. } => Color::BLACK,
            Effect::Temperature {
                ref sensor,
                ref stops,
            } => stop_color(stops, inputs.temperatures.get(sensor).copied().unwrap_or(f32::NAN)),
            Effect::Battery {
                ref device,
                ref stops,
                charging,
                charging_color,
            } => match crate::battery_level(&inputs.batteries, device) {
                Some(b) if charging && b.charging => charging_color,
                Some(b) => stop_color(stops, b.percent),
                None => stop_color(stops, f32::NAN),
            },
            Effect::None => Color::BLACK,
            Effect::Clouds {
                first,
                second,
                rainbow,
                scale,
                speed,
            } => {
                let tt = t * speed * 0.05;
                let n = fbm(x * scale * 3.0 + tt, y * scale * 1.5 - tt * 0.6);
                if rainbow {
                    Color::hsv(n * 1.2 + t * speed * 0.02, 0.9, 1.0)
                } else {
                    first.lerp(second, smooth(((n - 0.5) * 2.2 + 0.5).clamp(0.0, 1.0)))
                }
            }
            Effect::Aurora {
                first,
                second,
                speed,
                scale,
            } => {
                let tt = t * speed;
                let sway = 0.08 * (y * 4.0 + tt * 0.3).sin() + 0.1 * (noise(y * 2.0 + tt * 0.1, x * 1.5) - 0.5);
                let xs = (x + sway) * scale;
                let curtain = smooth(((noise(xs * 7.0, tt * 0.12) - 0.35) / 0.5).clamp(0.0, 1.0));
                let edge = 0.55 + 0.2 * noise(xs * 2.5, tt * 0.07 + 3.0);
                let fall = if y > edge {
                    1.0 - (y - edge) / 0.08
                } else {
                    1.0 - (edge - y) / 0.6
                };
                let rays = 0.6 + 0.4 * noise(xs * 25.0, tt * 0.4);
                let up = ((edge - y) / 0.6).clamp(0.0, 1.0);
                let c = if up < 0.5 {
                    first.lerp(TEAL, up * 2.0)
                } else {
                    TEAL.lerp(second, up * 2.0 - 1.0)
                };
                NIGHT.lerp(c, curtain * fall.clamp(0.0, 1.0) * rays)
            }
            Effect::LavaLamp {
                first,
                second,
                speed,
                size,
            } => {
                const BLOBS: [(f32, f32, f32, f32); 6] = [
                    (0.31, 0.0, 0.53, 1.7),
                    (0.23, 2.1, 0.41, 0.4),
                    (0.37, 4.2, 0.61, 3.1),
                    (0.19, 1.3, 0.47, 5.0),
                    (0.29, 3.6, 0.35, 2.4),
                    (0.43, 5.5, 0.57, 4.4),
                ];
                let tt = t * speed * 0.2;
                let mut field = 0.0;
                for (i, &(fx, px, fy, py)) in BLOBS.iter().enumerate() {
                    let bx = 0.5 + 0.4 * (tt * fx + px).sin();
                    let by = 0.5 + 0.45 * (tt * fy + py).sin();
                    let r = size * (0.7 + 0.3 * (tt * 0.5 + i as f32).sin());
                    let (dx, dy) = ((x - bx) * 2.0, y - by);
                    field += r * r / (dx * dx + dy * dy + 1e-4);
                }
                second.lerp(first, smooth(((field - 0.8) / 0.4).clamp(0.0, 1.0)))
            }
            Effect::Starfield {
                color,
                background,
                density,
                speed,
            } => {
                let (cx, cy) = ((x * 256.0).floor() as i32, (y * 256.0).floor() as i32);
                if hash(cx, cy, 11) >= density {
                    return background;
                }
                let rate = 0.3 + 1.7 * hash(cx, cy, 12);
                let twinkle = 0.5 + 0.5 * (t * speed * rate * 2.0 + hash(cx, cy, 13) * TAU).sin();
                background.lerp(color, (0.4 + 0.6 * hash(cx, cy, 14)) * twinkle.powi(3))
            }
            Effect::Matrix {
                color,
                background,
                speed,
                length,
            } => {
                let cx = (x * 64.0).floor() as i32;
                let len = length.max(0.02) * (0.6 + 0.8 * hash(cx, 0, 23));
                let period = 1.4 + len;
                let phase = t * speed * (0.6 + 0.8 * hash(cx, 0, 21)) * 0.5 + hash(cx, 0, 22) * 8.0;
                if hash(cx, (phase / period).floor() as i32, 24) < 0.3 {
                    return background;
                }
                let d = phase.rem_euclid(period) - 0.2 - y;
                if !(0.0..=len).contains(&d) {
                    return background;
                }
                if d < 0.03 {
                    return color.lerp(WHITE, 0.6);
                }
                let flicker = 0.75 + 0.25 * hash(cx, (y * 40.0).floor() as i32, (t * 6.0).floor() as i32);
                background.lerp(color, (1.0 - d / len).powi(2) * flicker)
            }
            Effect::Marquee {
                ref text,
                color,
                background,
                speed,
            } => {
                let (top, height, px_w) = match inputs.keyboards.first() {
                    Some(&([_, ky, kw, kh], full)) => (ky, kh, kw / if full { 22.0 } else { 18.0 }),
                    None => (0.0, 1.0, 0.1),
                };
                let (px_w, px_h) = (px_w.max(1e-3), (height / 5.0).max(1e-3));
                let row = ((y - top) / px_h).floor();
                let n = text.chars().take(MARQUEE_MAX).count();
                if !(0.0..5.0).contains(&row) || n == 0 {
                    return background;
                }
                let view = (1.0 / px_w).ceil();
                let col = (x / px_w + t * speed * 8.0).rem_euclid(n as f32 * 4.0 + view) - view;
                if col.is_nan() || col < 0.0 {
                    return background;
                }
                let col = col as usize;
                let g = text.chars().nth(col / 4).map_or(0, glyph);
                let lit = col % 4 < 3 && g >> ((4 - row as usize) * 3 + 2 - col % 4) & 1 == 1;
                if lit { color } else { background }
            }
            Effect::Checker {
                first,
                second,
                mode,
                size,
                angle,
                speed,
            } => {
                let a = angle.to_radians();
                let s = size.max(0.005);
                let u = ((x * a.cos() + y * a.sin() - t * speed * 0.1) / s).floor();
                let v = ((y * a.cos() - x * a.sin()) / s).floor();
                let odd = match mode {
                    Pattern::Checker => (u + v).rem_euclid(2.0) >= 1.0,
                    Pattern::Stripes => u.rem_euclid(2.0) >= 1.0,
                };
                if odd { second } else { first }
            }
            Effect::Spiral {
                first,
                second,
                rainbow,
                arms,
                twist,
                speed,
            } => {
                let (dx, dy) = (x - 0.5, y - 0.5);
                let (turn, r) = (dy.atan2(dx) / TAU, dx.hypot(dy));
                let phase = turn * arms.round().max(1.0) + r * twist - t * speed * 0.2;
                let k = smooth(0.5 + 0.5 * (phase * TAU).cos());
                if rainbow {
                    Color::hsv(r * 1.5 + turn - t * speed * 0.1, 1.0, 1.0).scale(k)
                } else {
                    second.lerp(first, k)
                }
            }
            Effect::Heartbeat {
                color,
                background,
                bpm,
            } => {
                let r = (x - 0.5).hypot(y - 0.5);
                let p = (t * bpm.max(1.0) / 60.0 - r * 0.15).rem_euclid(1.0);
                background.lerp(color, heartbeat(p))
            }
            Effect::Strobe {
                mode,
                first,
                second,
                rate,
            } => {
                let p = (t * rate).rem_euclid(1.0);
                match mode {
                    Flash::Strobe if p < 0.12 => WHITE,
                    Flash::Strobe => Color::BLACK,
                    Flash::Police => {
                        let sub = (p * 2.0).fract();
                        let on = sub < 0.18 || (0.3..0.48).contains(&sub);
                        match (on, p < 0.5, x < 0.5) {
                            (true, true, true) => first,
                            (true, false, false) => second,
                            _ => Color::BLACK,
                        }
                    }
                }
            }
            Effect::Daylight { demo, cycle_minutes } => {
                let hour = if demo {
                    t / (cycle_minutes.max(0.1) * 60.0) * 24.0
                } else {
                    inputs.hour
                };
                sky(hour, y)
            }
            Effect::Static { color } => color,
            Effect::Breathing { color, speed } => color.scale(0.5 - 0.5 * (t * speed * 2.0).cos()),
            Effect::Cycle { speed } => Color::hsv(t * speed * 0.1, 1.0, 1.0),
            Effect::Rainbow {
                speed,
                scale,
                angle,
            } => Color::hsv(along(x, y, angle) * scale - t * speed * 0.2, 1.0, 1.0),
            Effect::Gradient {
                from,
                to,
                speed,
                scale,
            } => {
                let phase = (x * scale - t * speed * 0.2).rem_euclid(1.0);
                from.lerp(to, 1.0 - (phase * 2.0 - 1.0).abs())
            }
            Effect::Wave {
                color,
                background,
                speed,
                width,
                angle,
            } => background.lerp(color, band(along(x, y, angle) - t * speed * 0.2, width)),
            Effect::Comet {
                color,
                background,
                speed,
                length,
                angle,
            } => {
                let behind = (t * speed * 0.3 - along(x, y, angle)).rem_euclid(1.0);
                let k = (1.0 - behind / length.max(1e-3)).clamp(0.0, 1.0);
                background.lerp(color, k * k)
            }
            Effect::Sparkle {
                color,
                background,
                speed,
                density,
            } => {
                let (cx, cy) = ((x * 256.0).floor() as i32, (y * 256.0).floor() as i32);
                let time = t * speed * 2.0 + hash(cx, cy, -1);
                let bucket = time.floor();
                if hash(cx, cy, bucket as i32) >= density {
                    return background;
                }
                background.lerp(color, (PI * (time - bucket)).sin())
            }
            Effect::Plasma { speed, scale } => {
                let (px, py, tt) = (x * scale * 6.0, y * scale * 6.0, t * speed);
                let v = (px + tt).sin()
                    + (py * 1.3 - tt * 0.8).sin()
                    + ((px + py) * 0.7 + tt * 0.6).sin()
                    + ((px - 3.0).hypot(py - 3.0) * 1.5 - tt).sin();
                Color::hsv(v * 0.125 + tt * 0.02, 1.0, 1.0)
            }
            Effect::Fire { speed, intensity } => {
                let rise = t * speed * 2.0;
                let n = 0.65 * noise(x * 6.0, y * 4.0 + rise)
                    + 0.35 * noise(x * 13.0, y * 9.0 + rise * 1.8);
                // Cooling with height lets the noise shape the flames.
                heat_color(0.7 * n + 0.45 - (1.0 - y) * 1.1 / intensity.max(0.05))
            }
            Effect::Ripple {
                color,
                background,
                speed,
                width,
                rings,
            } => {
                let r = (x - 0.5).hypot(y - 0.5);
                background.lerp(color, band(r * rings - t * speed * 0.3, width))
            }
            Effect::RadialRainbow {
                speed,
                repeats,
                twist,
            } => {
                let (dx, dy) = (x - 0.5, y - 0.5);
                let turn = dy.atan2(dx) / TAU;
                let hue = turn * repeats.round().max(1.0) + dx.hypot(dy) * twist - t * speed * 0.2;
                Color::hsv(hue, 1.0, 1.0)
            }
            Effect::ColorShift {
                first,
                second,
                third,
                use_third,
                speed,
            } => {
                let colors = [first, second, third];
                let count = if use_third { 3 } else { 2 };
                let p = (t * speed * 0.1).rem_euclid(1.0) * count as f32;
                let i = p as usize;
                colors[i % count].lerp(colors[(i + 1) % count], smooth(p.fract()))
            }
            Effect::AudioSpectrum {
                color,
                rainbow,
                sensitivity,
            } => {
                let i = ((x.clamp(0.0, 1.0) * AUDIO_BANDS as f32) as usize).min(AUDIO_BANDS - 1);
                let height = (inputs.audio.bands[i] * sensitivity).clamp(0.0, 1.0);
                let hue = i as f32 / AUDIO_BANDS as f32 * 0.85;
                let bar = if rainbow {
                    Color::hsv(hue, 1.0, 1.0)
                } else {
                    color
                };
                // A bar fades out over a sixteenth of the canvas at its top.
                bar.scale(height * 17.0 - (1.0 - y) * 16.0)
            }
            Effect::AudioPulse {
                color,
                sensitivity,
                floor,
            } => {
                let level = (inputs.audio.level * sensitivity).clamp(0.0, 1.0);
                color.scale(mix(floor, 1.0, level))
            }
            Effect::ScreenAmbience {
                saturation,
                brightness,
            } => {
                let Color(r, g, b) = inputs.screen.sample(x, y);
                let grey = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
                let f =
                    |c: u8| ((grey + (c as f32 - grey) * saturation) * brightness).round() as u8;
                Color(f(r), f(g), f(b))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioFrame, Press, ScreenFrame};

    fn at(e: &Effect, x: f32, y: f32, t: f32) -> Color {
        e.sample(x, y, t, &Inputs::default())
    }

    fn light(c: Color) -> f32 {
        c.0 as f32 + c.1 as f32 + c.2 as f32
    }

    fn busy_inputs() -> Inputs {
        let mut audio = AudioFrame {
            level: 0.6,
            bands: [0.0; AUDIO_BANDS],
        };
        for (i, b) in audio.bands.iter_mut().enumerate() {
            *b = i as f32 / AUDIO_BANDS as f32;
        }
        let pixels = (0..8u8).map(|i| Color(i * 30, 255 - i * 30, 90)).collect();
        Inputs {
            audio,
            screen: ScreenFrame {
                width: 4,
                height: 2,
                pixels,
            },
            presses: vec![
                Press {
                    x: 0.3,
                    y: 0.7,
                    age: 0.4,
                    hw: 0.02,
                    hh: 0.04,
                    seed: 0,
                },
                Press {
                    x: 0.8,
                    y: 0.9,
                    age: 0.1,
                    hw: 0.02,
                    hh: 0.04,
                    seed: 0,
                },
            ],
            keyboards: Vec::new(),
            temperatures: [("cpu/package".to_string(), 70.0)].into(),
            batteries: [(
                "mouse".to_string(),
                crate::BatteryLevel {
                    percent: 45.0,
                    charging: false,
                },
            )]
            .into(),
            hour: 0.0,
        }
    }

    #[test]
    fn static_ignores_position_and_time() {
        let e = Effect::Static {
            color: Color(1, 2, 3),
        };
        assert_eq!(at(&e, 0.0, 0.0, 0.0), at(&e, 0.9, 0.3, 42.0));
    }

    #[test]
    fn breathing_starts_dark() {
        let e = Effect::Breathing {
            color: Color(255, 255, 255),
            speed: 1.0,
        };
        assert_eq!(at(&e, 0.0, 0.0, 0.0), Color::BLACK);
    }

    #[test]
    fn rainbow_varies_across_canvas() {
        let e = Effect::default();
        assert_ne!(at(&e, 0.0, 0.5, 0.0), at(&e, 0.5, 0.5, 0.0));
    }

    #[test]
    fn serialises_with_kind_tag() {
        let json = serde_json::to_string(&Effect::Cycle { speed: 2.0 }).unwrap();
        assert_eq!(json, r#"{"kind":"cycle","speed":2.0}"#);
    }

    #[test]
    fn catalog_params_are_real_fields() {
        for info in Effect::catalog() {
            let json = serde_json::to_value(&info.default).unwrap();
            for p in &info.params {
                assert!(
                    json.get(p.name.as_ref()).is_some(),
                    "{} has no field {}",
                    info.label,
                    p.name
                );
            }
        }
    }

    #[test]
    fn catalog_covers_every_field_with_a_matching_control() {
        for info in Effect::catalog() {
            let json = serde_json::to_value(&info.default).unwrap();
            let fields = json.as_object().unwrap();
            assert_eq!(fields.len() - 1, info.params.len(), "{}", info.label);
            for p in &info.params {
                let value = &fields[p.name.as_ref()];
                match p.control {
                    Control::Range { min, max, step } => {
                        let v = value.as_f64().unwrap() as f32;
                        assert!(min < max && step > 0.0, "{} {}", info.label, p.name);
                        assert!(
                            (min..=max).contains(&v),
                            "{} {} out of range",
                            info.label,
                            p.name
                        );
                    }
                    Control::Color => assert_eq!(value.as_array().unwrap().len(), 3),
                    Control::Toggle => assert!(value.is_boolean()),
                    Control::Choice { ref options } => {
                        assert!(options.iter().any(|o| o == value.as_str().unwrap()), "{} {}", info.label, p.name);
                        for o in options {
                            let mut v = json.clone();
                            v[p.name.as_ref()] = serde_json::json!(o);
                            serde_json::from_value::<Effect>(v).unwrap();
                        }
                    }
                    Control::Keys | Control::KeyColours | Control::Stops { .. } => {
                        assert!(value.is_array())
                    }
                    Control::Sensor | Control::Battery => assert!(value.is_string()),
                    Control::Text { max } => {
                        assert!(value.as_str().unwrap().chars().count() <= max)
                    }
                }
            }
        }
    }

    #[test]
    fn catalog_labels_and_kinds_are_unique() {
        let catalog = Effect::catalog();
        assert_eq!(catalog.len(), 36);
        for (i, a) in catalog.iter().enumerate() {
            for b in &catalog[i + 1..] {
                assert_ne!(a.label, b.label);
                assert_ne!(
                    std::mem::discriminant(&a.default),
                    std::mem::discriminant(&b.default)
                );
            }
        }
    }

    #[test]
    fn defaults_round_trip_through_json() {
        for info in Effect::catalog() {
            let json = serde_json::to_string(&info.default).unwrap();
            let back: Effect = serde_json::from_str(&json).unwrap();
            assert_eq!(back, info.default, "{json}");
        }
    }

    #[test]
    fn kinds_are_snake_case() {
        let kinds: Vec<String> = Effect::catalog()
            .iter()
            .map(|i| {
                serde_json::to_value(&i.default).unwrap()["kind"]
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        let expected = [
            "none",
            "rainbow",
            "gradient",
            "cycle",
            "breathing",
            "static",
            "wave",
            "comet",
            "sparkle",
            "plasma",
            "fire",
            "ripple",
            "radial_rainbow",
            "color_shift",
            "audio_spectrum",
            "audio_pulse",
            "screen_ambience",
            "temperature",
            "battery",
            "snowfall",
            "rain",
            "embers",
            "fireflies",
            "meteors",
            "bubbles",
            "clouds",
            "aurora",
            "lava_lamp",
            "starfield",
            "matrix",
            "marquee",
            "checker",
            "spiral",
            "heartbeat",
            "strobe",
            "daylight",
        ];
        assert_eq!(kinds, expected);
    }

    #[test]
    fn sampling_never_panics_and_is_deterministic() {
        let inputs = busy_inputs();
        let times = [0.0, 0.016, 1.0, 7.3, 1000.0, 1.0e7, -3.0];
        for info in Effect::catalog() {
            let e = &info.default;
            for &t in &times {
                for xi in 0..=8 {
                    for yi in 0..=8 {
                        let (x, y) = (xi as f32 / 8.0, yi as f32 / 8.0);
                        assert_eq!(
                            e.sample(x, y, t, &inputs),
                            e.sample(x, y, t, &inputs),
                            "{}",
                            info.label
                        );
                    }
                }
            }
            for v in [
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                -1.0,
                2.0,
                1.0e30,
            ] {
                e.sample(v, v, v, &inputs);
                e.sample(v, 0.5, 1.0, &Inputs::default());
            }
        }
    }

    #[test]
    fn input_flags_match_what_sampling_reads() {
        let busy = busy_inputs();
        let audio = Inputs {
            audio: busy.audio,
            ..Inputs::default()
        };
        let screen = Inputs {
            screen: busy.screen.clone(),
            ..Inputs::default()
        };
        let keys = Inputs {
            presses: busy.presses,
            ..Inputs::default()
        };
        for info in Effect::catalog() {
            let e = &info.default;
            let reacts = |inputs: &Inputs| {
                (0..=8).any(|i| {
                    let (x, y) = (i as f32 / 8.0, 1.0 - i as f32 / 16.0);
                    e.sample(x, y, 2.5, inputs) != at(e, x, y, 2.5)
                })
            };
            assert_eq!(e.uses_audio(), reacts(&audio), "{}", info.label);
            assert_eq!(e.uses_screen(), reacts(&screen), "{}", info.label);
            assert!(!reacts(&keys), "{}", info.label);
        }
    }

    #[test]
    fn odd_parameter_values_never_panic() {
        let inputs = busy_inputs();
        for info in Effect::catalog() {
            let json = serde_json::to_value(&info.default).unwrap();
            for p in &info.params {
                let Control::Range { min, max, .. } = p.control else {
                    continue;
                };
                // 1e39 becomes infinity as an f32.
                for v in [
                    min as f64, max as f64, 0.0, -1.0, 1.0e-9, -1.0e6, 1.0e6, 1.0e39,
                ] {
                    let mut json = json.clone();
                    json[p.name.as_ref()] = v.into();
                    let e: Effect = serde_json::from_value(json).unwrap();
                    for (x, y, t) in [
                        (0.0, 0.0, 0.0),
                        (0.5, 0.5, 1.7),
                        (1.0, 1.0, 9.0e4),
                        (0.3, 0.9, -4.0),
                    ] {
                        e.sample(x, y, t, &inputs);
                    }
                }
            }
        }
    }

    #[test]
    fn wave_band_sits_on_the_background() {
        let (c, bg) = (Color(255, 0, 0), Color(0, 0, 40));
        let e = Effect::Wave {
            color: c,
            background: bg,
            speed: 1.0,
            width: 0.2,
            angle: 0.0,
        };
        assert_eq!(at(&e, 0.5, 0.5, 0.0), c);
        assert_eq!(at(&e, 0.1, 0.5, 0.0), bg);
        // One fifth of a period later the band has moved along x.
        assert_eq!(at(&e, 0.7, 0.2, 1.0), c);
        let up = Effect::Wave {
            color: c,
            background: bg,
            speed: 1.0,
            width: 0.2,
            angle: 90.0,
        };
        assert_eq!(at(&up, 0.1, 0.5, 0.0), c);
        assert_eq!(at(&up, 0.5, 0.1, 0.0), bg);
    }

    #[test]
    fn comet_head_leads_a_fading_tail() {
        let c = Color(255, 255, 255);
        let e = Effect::Comet {
            color: c,
            background: Color::BLACK,
            speed: 1.0,
            length: 0.5,
            angle: 0.0,
        };
        // At t = 1 the head is at x = 0.3.
        let head = light(at(&e, 0.3, 0.5, 1.0));
        let mid = light(at(&e, 0.15, 0.5, 1.0));
        let end = light(at(&e, 0.0, 0.5, 1.0));
        assert!(head > mid && mid > end, "{head} {mid} {end}");
        assert_eq!(at(&e, 0.4, 0.5, 1.0), Color::BLACK);
    }

    #[test]
    fn sparkle_density_sets_how_many_points_twinkle() {
        let (c, bg) = (Color(255, 255, 255), Color(0, 0, 20));
        let lit = |density: f32| {
            let e = Effect::Sparkle {
                color: c,
                background: bg,
                speed: 1.0,
                density,
            };
            let mut n = 0;
            for xi in 0..32 {
                for yi in 0..32 {
                    n += (at(&e, xi as f32 / 32.0, yi as f32 / 32.0, 3.1) != bg) as u32;
                }
            }
            n
        };
        assert_eq!(lit(0.0), 0);
        assert!((150..450).contains(&lit(0.3)), "{}", lit(0.3));
        assert!(lit(1.0) > 900, "{}", lit(1.0));
        // Every point comes and goes.
        let e = Effect::Sparkle {
            color: c,
            background: bg,
            speed: 1.0,
            density: 0.3,
        };
        for xi in 0..8 {
            let on = (0..40)
                .filter(|&i| at(&e, xi as f32 / 8.0, 0.4, i as f32 * 0.5) != bg)
                .count();
            assert!((1..40).contains(&on), "{on}");
        }
    }

    #[test]
    fn plasma_moves_and_varies() {
        let e = Effect::Plasma {
            speed: 1.0,
            scale: 1.0,
        };
        assert_ne!(at(&e, 0.1, 0.1, 0.0), at(&e, 0.6, 0.8, 0.0));
        assert_ne!(at(&e, 0.4, 0.4, 0.0), at(&e, 0.4, 0.4, 1.0));
    }

    #[test]
    fn fire_is_brighter_at_the_bottom() {
        let e = Effect::Fire {
            speed: 1.0,
            intensity: 1.0,
        };
        let mean = |y: f32| {
            let mut sum = 0.0;
            for xi in 0..16 {
                for ti in 0..40 {
                    sum += light(at(&e, xi as f32 / 16.0, y, ti as f32 * 0.13));
                }
            }
            sum / 640.0
        };
        let (top, middle, bottom) = (mean(0.05), mean(0.5), mean(0.95));
        assert!(bottom > middle && middle > top, "{top} {middle} {bottom}");
        assert!(bottom > 300.0 && top < 100.0, "{top} {bottom}");
    }

    #[test]
    fn fire_flickers() {
        let e = Effect::Fire {
            speed: 1.0,
            intensity: 1.0,
        };
        assert_ne!(at(&e, 0.5, 0.8, 0.0), at(&e, 0.5, 0.8, 0.4));
    }

    #[test]
    fn ripple_rings_are_round_and_expand() {
        let e = Effect::Ripple {
            color: CYAN,
            background: NAVY,
            speed: 1.0,
            width: 0.4,
            rings: 3.0,
        };
        for t in [0.0, 0.7, 2.0] {
            assert_eq!(at(&e, 0.8, 0.5, t), at(&e, 0.2, 0.5, t));
            assert_eq!(at(&e, 0.8, 0.5, t), at(&e, 0.5, 0.8, t));
        }
        // The ring at radius 0.25 has grown to 0.4 one second later.
        let ring = Effect::Ripple {
            color: CYAN,
            background: NAVY,
            speed: 1.0,
            width: 0.2,
            rings: 2.0,
        };
        assert_eq!(at(&ring, 0.75, 0.5, 0.0), CYAN);
        assert_eq!(at(&ring, 0.9, 0.5, 0.0), NAVY);
        assert_eq!(at(&ring, 0.9, 0.5, 1.0), CYAN);
        assert_eq!(at(&ring, 0.75, 0.5, 1.0), NAVY);
    }

    #[test]
    fn radial_rainbow_follows_the_angle_and_rotates() {
        let e = Effect::RadialRainbow {
            speed: 1.0,
            repeats: 1.0,
            twist: 0.0,
        };
        assert_eq!(at(&e, 0.9, 0.5, 0.0), Color(255, 0, 0));
        assert_eq!(at(&e, 0.9, 0.5, 0.0), at(&e, 0.6, 0.5, 0.0));
        assert_ne!(at(&e, 0.9, 0.5, 0.0), at(&e, 0.5, 0.9, 0.0));
        assert_ne!(at(&e, 0.9, 0.5, 0.0), at(&e, 0.9, 0.5, 1.0));
        let twice = Effect::RadialRainbow {
            speed: 1.0,
            repeats: 2.0,
            twist: 0.0,
        };
        assert_eq!(at(&twice, 0.9, 0.5, 0.0), at(&twice, 0.1, 0.5, 0.0));
    }

    #[test]
    fn colour_shift_visits_each_colour_in_turn() {
        let (a, b, c) = (Color(255, 0, 0), Color(0, 255, 0), Color(0, 0, 255));
        let three = Effect::ColorShift {
            first: a,
            second: b,
            third: c,
            use_third: true,
            speed: 1.0,
        };
        // Speed 1 is a ten second cycle.
        assert_eq!(at(&three, 0.2, 0.9, 0.0), a);
        assert_eq!(at(&three, 0.2, 0.9, 10.0 / 3.0 + 0.001), b);
        assert_eq!(at(&three, 0.2, 0.9, 20.0 / 3.0 + 0.001), c);
        assert_eq!(at(&three, 0.2, 0.9, 5.0), Color(0, 128, 128));
        let two = Effect::ColorShift {
            first: a,
            second: b,
            third: c,
            use_third: false,
            speed: 1.0,
        };
        assert_eq!(at(&two, 0.0, 0.0, 5.0), b);
        assert_eq!(at(&two, 0.0, 0.0, 2.5), Color(128, 128, 0));
        for i in 0..200 {
            assert_eq!(at(&two, 0.0, 0.0, i as f32 * 0.05).2, 0);
        }
    }

    #[test]
    fn spectrum_lights_the_columns_of_the_loud_band() {
        let mut inputs = Inputs::default();
        inputs.audio.bands[4] = 1.0;
        let green = Color(0, 255, 0);
        let e = Effect::AudioSpectrum {
            color: green,
            rainbow: false,
            sensitivity: 1.0,
        };
        for band in 0..AUDIO_BANDS {
            let x = (band as f32 + 0.5) / AUDIO_BANDS as f32;
            for y in [0.05, 0.5, 0.95] {
                let expected = if band == 4 { green } else { Color::BLACK };
                assert_eq!(e.sample(x, y, 0.0, &inputs), expected, "band {band} y {y}");
            }
        }
    }

    #[test]
    fn spectrum_bars_grow_from_the_bottom() {
        let mut inputs = Inputs::default();
        inputs.audio.bands = [0.5; AUDIO_BANDS];
        let e = Effect::AudioSpectrum {
            color: WHITE,
            rainbow: false,
            sensitivity: 1.0,
        };
        assert_eq!(e.sample(0.3, 0.9, 0.0, &inputs), WHITE);
        assert_eq!(e.sample(0.3, 0.2, 0.0, &inputs), Color::BLACK);
        let loud = Effect::AudioSpectrum {
            color: WHITE,
            rainbow: false,
            sensitivity: 2.0,
        };
        assert_eq!(loud.sample(0.3, 0.2, 0.0, &inputs), WHITE);
    }

    #[test]
    fn spectrum_colours_bars_by_band() {
        let mut inputs = Inputs::default();
        inputs.audio.bands = [1.0; AUDIO_BANDS];
        let e = Effect::AudioSpectrum {
            color: WHITE,
            rainbow: true,
            sensitivity: 1.0,
        };
        assert_eq!(e.sample(0.0, 0.5, 0.0, &inputs), Color(255, 0, 0));
        assert_ne!(
            e.sample(0.0, 0.5, 0.0, &inputs),
            e.sample(0.5, 0.5, 0.0, &inputs)
        );
        assert_ne!(
            e.sample(0.5, 0.5, 0.0, &inputs),
            e.sample(1.0, 0.5, 0.0, &inputs)
        );
    }

    #[test]
    fn pulse_follows_the_level() {
        let c = Color(200, 100, 0);
        let e = Effect::AudioPulse {
            color: c,
            sensitivity: 1.0,
            floor: 0.0,
        };
        let mut inputs = Inputs::default();
        assert_eq!(e.sample(0.5, 0.5, 0.0, &inputs), Color::BLACK);
        inputs.audio.level = 0.5;
        assert_eq!(e.sample(0.5, 0.5, 0.0, &inputs), Color(100, 50, 0));
        inputs.audio.level = 1.0;
        assert_eq!(e.sample(0.1, 0.9, 5.0, &inputs), c);
        let idle = Effect::AudioPulse {
            color: c,
            sensitivity: 1.0,
            floor: 0.5,
        };
        assert_eq!(
            idle.sample(0.5, 0.5, 0.0, &Inputs::default()),
            Color(100, 50, 0)
        );
    }

    #[test]
    fn ambience_returns_the_screen_pixel() {
        let inputs = busy_inputs();
        let e = Effect::ScreenAmbience {
            saturation: 1.0,
            brightness: 1.0,
        };
        for xi in 0..=10 {
            for yi in 0..=10 {
                let (x, y) = (xi as f32 / 10.0, yi as f32 / 10.0);
                assert_eq!(e.sample(x, y, 4.0, &inputs), inputs.screen.sample(x, y));
            }
        }
        assert_eq!(e.sample(0.5, 0.5, 0.0, &Inputs::default()), Color::BLACK);
    }

    #[test]
    fn ambience_boosts_saturation_and_brightness() {
        let pixel = Color(120, 100, 80);
        let screen = ScreenFrame {
            width: 1,
            height: 1,
            pixels: vec![pixel],
        };
        let inputs = Inputs {
            screen,
            ..Inputs::default()
        };
        let sample = |saturation, brightness| {
            Effect::ScreenAmbience {
                saturation,
                brightness,
            }
            .sample(0.5, 0.5, 0.0, &inputs)
        };
        let vivid = sample(2.0, 1.0);
        assert!(vivid.0 > pixel.0 && vivid.2 < pixel.2, "{vivid:?}");
        let grey = sample(0.0, 1.0);
        assert!(grey.0 == grey.1 && grey.1 == grey.2, "{grey:?}");
        assert_eq!(sample(1.0, 2.0), Color(240, 200, 160));
        assert_eq!(sample(1.0, 3.0), Color(255, 255, 240));
    }

    fn stops(list: &[(f32, Color)]) -> Vec<Stop> {
        list.iter().map(|&(temp, color)| Stop { temp, color }).collect()
    }

    #[test]
    fn stops_are_sorted_before_use() {
        let (blue, red) = (Color(0, 0, 255), Color(255, 0, 0));
        let list = stops(&[(80.0, red), (40.0, blue)]);
        assert_eq!(stop_color(&list, 30.0), blue);
        assert_eq!(stop_color(&list, 90.0), red);
        assert_eq!(stop_color(&list, 60.0), Color(128, 0, 128));
    }

    #[test]
    fn stops_hold_their_colour_outside_the_range() {
        let list = stops(&[(40.0, Color(0, 200, 255)), (85.0, Color(255, 0, 0))]);
        assert_eq!(stop_color(&list, -20.0), Color(0, 200, 255));
        assert_eq!(stop_color(&list, 40.0), Color(0, 200, 255));
        assert_eq!(stop_color(&list, 85.0), Color(255, 0, 0));
        assert_eq!(stop_color(&list, 150.0), Color(255, 0, 0));
        assert_eq!(stop_color(&list, f32::NAN), Color(0, 200, 255));
    }

    #[test]
    fn stops_blend_only_their_neighbours() {
        let list = stops(&[
            (40.0, Color(0, 0, 0)),
            (60.0, Color(200, 0, 0)),
            (80.0, Color(200, 200, 0)),
        ]);
        assert_eq!(stop_color(&list, 50.0), Color(100, 0, 0));
        assert_eq!(stop_color(&list, 60.0), Color(200, 0, 0));
        assert_eq!(stop_color(&list, 70.0), Color(200, 100, 0));
        assert_eq!(stop_color(&list, 75.0), Color(200, 150, 0));
    }

    #[test]
    fn odd_stops_never_panic() {
        assert_eq!(stop_color(&[], 50.0), Color::BLACK);
        let same = stops(&[(60.0, Color(1, 1, 1)), (60.0, Color(9, 9, 9))]);
        for t in [59.0, 60.0, 61.0] {
            stop_color(&same, t);
        }
        let odd = stops(&[(f32::NAN, Color(5, 5, 5)), (50.0, Color(7, 7, 7))]);
        assert_eq!(stop_color(&odd, 10.0), Color(7, 7, 7));
    }

    #[test]
    fn temperature_follows_its_sensor_or_shows_the_coldest_stop() {
        let e = Effect::Temperature {
            sensor: "cpu/package".into(),
            stops: stops(&[(85.0, Color(255, 0, 0)), (40.0, Color(0, 200, 255))]),
        };
        assert_eq!(at(&e, 0.5, 0.5, 0.0), Color(0, 200, 255));
        let hot = Inputs {
            temperatures: [("cpu/package".to_string(), 90.0), ("gpu0/temp".to_string(), 20.0)].into(),
            ..Inputs::default()
        };
        assert_eq!(e.sample(0.1, 0.9, 3.0, &hot), Color(255, 0, 0));
        assert_eq!(e.sample(0.1, 0.9, 3.0, &hot), e.sample(0.8, 0.2, 9.0, &hot));
    }

    #[test]
    fn temperature_settings_round_trip_through_json() {
        let json = r#"{"kind":"temperature","sensor":"gpu0/temp","stops":[{"temp":30.0,"color":[1,2,3]},{"temp":70.5,"color":[4,5,6]}]}"#;
        let e: Effect = serde_json::from_str(json).unwrap();
        assert_eq!(
            e,
            Effect::Temperature {
                sensor: "gpu0/temp".into(),
                stops: stops(&[(30.0, Color(1, 2, 3)), (70.5, Color(4, 5, 6))]),
            }
        );
        assert_eq!(serde_json::to_string(&e).unwrap(), json);
    }

    fn battery_inputs(list: &[(&str, f32, bool)]) -> Inputs {
        Inputs {
            batteries: list
                .iter()
                .map(|&(k, percent, charging)| {
                    (k.to_string(), crate::BatteryLevel { percent, charging })
                })
                .collect(),
            ..Inputs::default()
        }
    }

    #[test]
    fn battery_maps_its_level_to_the_stages() {
        let (red, green) = (Color(255, 0, 0), Color(0, 200, 0));
        let e = Effect::Battery {
            device: "mouse".into(),
            stops: stops(&[(100.0, green), (10.0, red)]),
            charging: false,
            charging_color: Color(0, 0, 255),
        };
        let at = |p| e.sample(0.5, 0.5, 0.0, &battery_inputs(&[("mouse", p, false)]));
        assert_eq!(at(5.0), red);
        assert_eq!(at(100.0), green);
        assert_eq!(at(55.0), red.lerp(green, 0.5));
        assert_eq!(e.sample(0.5, 0.5, 0.0, &Inputs::default()), red);
    }

    #[test]
    fn battery_follows_the_lowest_and_shows_charging_only_when_asked() {
        let (red, green, blue) = (Color(255, 0, 0), Color(0, 200, 0), Color(0, 0, 255));
        let mut e = Effect::Battery {
            device: String::new(),
            stops: stops(&[(10.0, red), (100.0, green)]),
            charging: false,
            charging_color: blue,
        };
        let inputs = battery_inputs(&[("mouse", 100.0, false), ("pad", 10.0, true)]);
        assert_eq!(e.sample(0.5, 0.5, 0.0, &inputs), red);
        if let Effect::Battery { charging, .. } = &mut e {
            *charging = true;
        }
        assert_eq!(e.sample(0.5, 0.5, 0.0, &inputs), blue);
        let idle = battery_inputs(&[("mouse", 100.0, false)]);
        assert_eq!(e.sample(0.5, 0.5, 0.0, &idle), green);
    }

    #[test]
    fn battery_settings_round_trip_through_json() {
        let json = r#"{"kind":"battery","device":"logitech-1","stops":[{"temp":15.0,"color":[1,2,3]},{"temp":90.0,"color":[4,5,6]}],"charging":true,"charging_color":[7,8,9]}"#;
        let e: Effect = serde_json::from_str(json).unwrap();
        assert_eq!(
            e,
            Effect::Battery {
                device: "logitech-1".into(),
                stops: stops(&[(15.0, Color(1, 2, 3)), (90.0, Color(4, 5, 6))]),
                charging: true,
                charging_color: Color(7, 8, 9),
            }
        );
        assert_eq!(serde_json::to_string(&e).unwrap(), json);
    }

    fn kind(e: &Effect) -> String {
        serde_json::to_value(e).unwrap()["kind"].as_str().unwrap().to_string()
    }

    #[test]
    fn new_effects_light_up_and_vary() {
        let new = [
            "clouds", "aurora", "lava_lamp", "starfield", "matrix", "marquee", "checker", "spiral",
            "heartbeat", "strobe", "daylight",
        ];
        for info in Effect::catalog().iter().filter(|i| new.contains(&kind(&i.default).as_str())) {
            let mut seen = Vec::new();
            for ti in 0..12 {
                for xi in 0..=16 {
                    for yi in 0..=8 {
                        let c = at(&info.default, xi as f32 / 16.0, yi as f32 / 8.0, ti as f32 * 0.43);
                        if !seen.contains(&c) {
                            seen.push(c);
                        }
                    }
                }
            }
            assert!(seen.iter().any(|&c| light(c) > 40.0), "{} is dark", info.label);
            assert!(seen.len() > 1, "{} never changes", info.label);
        }
    }

    #[test]
    fn particle_effects_fill_the_background_unless_a_layer() {
        let d = crate::Device::grid("a", "A", crate::DeviceKind::Strip, [0.0, 0.0, 1.0, 1.0], 20, 10);
        let leds = crate::Leds::build([(&d, &[][..])].into_iter());
        let covered: Vec<usize> = (0..leds.len()).collect();
        let inputs = Inputs::default();
        for info in Effect::catalog().iter().filter(|i| i.default.particles().is_some()) {
            let bg = info.default.particles().unwrap().1.background;
            let mut scratch = crate::Scratch::default();
            let mut out = Vec::new();
            for layer in [false, true] {
                let pass = crate::Pass { leds: &leds, covered: &covered, t: 0.0, dt: 0.0, inputs: &inputs };
                info.default.draw(&mut scratch, &pass, layer, &mut out);
                assert_eq!(out.len(), leds.len());
                if !layer {
                    assert!(out.iter().all(|o| o.1 == 1.0), "{}", info.label);
                    assert!(out.iter().any(|o| o.0 != bg), "{}", info.label);
                } else {
                    assert!(out.iter().any(|o| o.1 < 1.0), "{}", info.label);
                }
            }
        }
    }

    #[test]
    fn particle_colours_load_from_every_mode() {
        for mode in ["single", "random", "fade_to_second", "rainbow", "by_position"] {
            let mut v = serde_json::to_value(&Effect::catalog()[19].default).unwrap();
            v["colors"] = serde_json::json!(mode);
            assert!(serde_json::from_value::<Effect>(v).unwrap().particles().is_some());
        }
    }

    fn marquee(text: &str) -> Effect {
        Effect::Marquee {
            text: text.into(),
            color: WHITE,
            background: Color::BLACK,
            speed: 1.0,
        }
    }

    #[test]
    fn marquee_draws_its_letters_and_scrolls() {
        // Without a keyboard a font pixel is 0.1 wide and 0.2 tall; at t = 1.25 the text starts at x = 0.
        let e = marquee("i");
        assert_eq!(at(&e, 0.05, 0.1, 1.25), WHITE);
        assert_eq!(at(&e, 0.25, 0.1, 1.25), WHITE);
        assert_eq!(at(&e, 0.35, 0.1, 1.25), Color::BLACK);
        assert_eq!(at(&e, 0.05, 0.3, 1.25), Color::BLACK);
        assert_eq!(at(&e, 0.15, 0.3, 1.25), WHITE);
        assert_eq!(at(&e, 0.15, 0.3, 0.0), Color::BLACK);
        assert_eq!(at(&marquee("I"), 0.15, 0.3, 1.25), WHITE);
        for text in ["", "\u{1F98A}\u{1F98A}", &"W".repeat(400)] {
            for t in [0.0, 1.25, 1.0e7, f32::NAN] {
                at(&marquee(text), 0.5, 0.5, t);
            }
        }
        let board = Inputs {
            keyboards: vec![([0.2, 0.5, 0.6, 0.3], false)],
            ..Inputs::default()
        };
        let e = marquee("8888888888");
        for i in 0..40 {
            assert_eq!(e.sample(i as f32 / 40.0, 0.3, 2.0, &board), Color::BLACK);
        }
        assert!((0..40).any(|i| e.sample(i as f32 / 40.0, 0.55, 2.0, &board) == WHITE));
    }

    #[test]
    fn daylight_follows_the_hour() {
        let e = Effect::Daylight {
            demo: false,
            cycle_minutes: 2.0,
        };
        let sky = |hour: f32, y: f32| {
            e.sample(0.5, y, 0.0, &Inputs {
                hour,
                ..Inputs::default()
            })
        };
        assert!(light(sky(12.0, 0.2)) > light(sky(0.0, 0.2)) + 200.0);
        assert!(light(sky(0.0, 0.5)) > 0.0);
        assert!(sky(6.5, 0.95).0 > sky(6.5, 0.95).2);
        assert_eq!(sky(24.0, 0.3), sky(0.0, 0.3));
        sky(f32::NAN, f32::NAN);
        let demo = Effect::Daylight {
            demo: true,
            cycle_minutes: 1.0,
        };
        // A minute is a day, so 30 s is noon.
        assert!(light(at(&demo, 0.5, 0.2, 30.0)) > light(at(&demo, 0.5, 0.2, 0.0)) + 200.0);
    }

    #[test]
    fn heartbeat_beats_twice_then_rests() {
        let e = Effect::Heartbeat {
            color: RED,
            background: Color::BLACK,
            bpm: 60.0,
        };
        let r = |t: f32| at(&e, 0.5, 0.5, t).0;
        assert!(r(0.06) > 240 && r(0.28) > 160 && r(0.28) < r(0.06));
        assert!(r(0.17) < 60 && r(0.7) < 5);
        assert_eq!(r(1.06), r(0.06));
    }

    #[test]
    fn police_lights_take_turns() {
        let e = Effect::Strobe {
            mode: Flash::Police,
            first: RED,
            second: BLUE,
            rate: 1.0,
        };
        assert_eq!(at(&e, 0.2, 0.5, 0.05), RED);
        assert_eq!(at(&e, 0.8, 0.5, 0.05), Color::BLACK);
        assert_eq!(at(&e, 0.8, 0.5, 0.55), BLUE);
        assert_eq!(at(&e, 0.2, 0.5, 0.55), Color::BLACK);
        let strobe = Effect::Strobe {
            mode: Flash::Strobe,
            first: RED,
            second: BLUE,
            rate: 2.0,
        };
        assert_eq!(at(&strobe, 0.7, 0.2, 0.02), WHITE);
        assert_eq!(at(&strobe, 0.7, 0.2, 0.3), Color::BLACK);
    }

    #[test]
    fn checker_alternates_and_stripes_run_one_way() {
        let (a, b) = (WHITE, Color::BLACK);
        let checker = Effect::Checker {
            first: a,
            second: b,
            mode: Pattern::Checker,
            size: 0.1,
            angle: 0.0,
            speed: 0.0,
        };
        assert_eq!(at(&checker, 0.05, 0.05, 0.0), a);
        assert_eq!(at(&checker, 0.15, 0.05, 0.0), b);
        assert_eq!(at(&checker, 0.15, 0.15, 0.0), a);
        let stripes = Effect::Checker {
            first: a,
            second: b,
            mode: Pattern::Stripes,
            size: 0.1,
            angle: 0.0,
            speed: 0.0,
        };
        assert_eq!(at(&stripes, 0.15, 0.05, 0.0), b);
        assert_eq!(at(&stripes, 0.15, 0.95, 0.0), b);
        assert_eq!(at(&stripes, 0.25, 0.5, 0.0), a);
    }

    #[test]
    fn matrix_heads_lead_fading_green_tails() {
        let e = Effect::Matrix {
            color: Color(0, 255, 70),
            background: Color::BLACK,
            speed: 1.0,
            length: 0.4,
        };
        let mut lit = 0;
        for xi in 0..64 {
            for yi in 0..40 {
                let c = at(&e, (xi as f32 + 0.5) / 64.0, yi as f32 / 40.0, 3.0);
                if c != Color::BLACK {
                    lit += 1;
                    assert!(c.1 >= c.0 && c.1 >= c.2, "{c:?}");
                }
            }
        }
        assert!((100..1800).contains(&lit), "{lit}");
    }
}
