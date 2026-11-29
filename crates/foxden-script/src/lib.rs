//! FoxDen's sandboxed lighting-effect language. See README.md for the reference.

mod compile;
mod parse;
mod run;
mod vm;

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::Serialize;
use serde_json::{Map, Value};

pub use run::Instance;

/// One LED's output: rgb 0..=255 and alpha 0..=1.
pub type Pixel = ([u8; 3], f32);

/// Largest accepted effect, in bytes of JSON.
pub const MAX_SOURCE_BYTES: usize = 16 * 1024;
/// Longest accepted expression, in characters.
pub const MAX_EXPR_CHARS: usize = 1000;
/// Deepest accepted nesting of parentheses, operators and calls.
pub const MAX_DEPTH: usize = 32;
pub const MAX_PARAMS: usize = 16;
pub const MAX_LETS: usize = 32;
pub const MAX_VARS: usize = 32;
pub const MAX_STATE: usize = 8;
/// Custom particle fields beyond the built-in ones.
pub const MAX_FIELDS: usize = 16;
pub const MAX_PARTICLES: usize = 512;
pub const MAX_OPTIONS: usize = 16;
pub const MAX_ARGS: usize = 16;
/// Presses beyond this many in one frame are ignored.
pub const MAX_PRESSES: usize = 64;
/// Default per-frame operation budget.
pub const DEFAULT_BUDGET: u64 = 400_000;

/// The language guide for assistants, served by `describe_effect_language`.
pub const GUIDE: &str = include_str!("../guide.txt");

/// Example effects, each a complete effect JSON.
pub const EXAMPLES: &[&str] = &[
    include_str!("../effects/snowfall.json"),
    include_str!("../effects/fire.json"),
    include_str!("../effects/audio_bars.json"),
    include_str!("../effects/temp_gauge.json"),
    include_str!("../effects/key_ripple.json"),
    include_str!("../effects/aurora.json"),
];

/// One problem found in an effect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diag {
    /// Where: "color", "params[1].max", "emitter.update.vx", or "" for the whole effect.
    pub path: String,
    /// Char offset in that expression, when the problem is inside one.
    pub pos: Option<usize>,
    pub message: String,
}

impl std::fmt::Display for Diag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.path.is_empty(), self.pos) {
            (true, _) => write!(f, "{}", self.message),
            (false, Some(p)) => write!(f, "{} (at character {p}): {}", self.path, self.message),
            (false, None) => write!(f, "{}: {}", self.path, self.message),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ParamKind {
    Range { min: f32, max: f32, step: f32 },
    Color,
    Choice { options: Vec<String> },
    Toggle,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ParamDef {
    pub name: String,
    pub label: String,
    pub kind: ParamKind,
    /// A number, "#rrggbb", an option name, or a bool.
    pub default: Value,
}

/// Which live inputs an effect reads, so the host only gathers those.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Uses {
    pub audio: bool,
    pub keys: bool,
    pub temps: bool,
    pub battery: bool,
    pub clock: bool,
}

/// Per-frame inputs.
#[derive(Debug, Clone, Copy)]
pub struct FrameIn<'a> {
    pub t: f32,
    pub dt: f32,
    pub level: f32,
    pub bands: [f32; 16],
    pub temps: &'a BTreeMap<String, f32>,
    /// Percent of the lowest battery, NaN if none.
    pub battery: f32,
    pub charging: bool,
    /// Local wall-clock hour, 0..24 with fraction.
    pub hour: f32,
    pub presses: &'a [PressIn],
}

/// A recent key press on the canvas; `hw`/`hh` are half the key's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PressIn {
    pub x: f32,
    pub y: f32,
    pub age: f32,
    pub hw: f32,
    pub hh: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LedIn {
    pub x: f32,
    pub y: f32,
    pub index: u32,
    /// `device_hash` of the device id.
    pub device: u32,
    /// 0 motherboard, 1 memory, 2 gpu, 3 keyboard, 4 mouse, 5 strip, 6 other.
    pub kind: u8,
    /// Key code of the LED's key, 0 if none.
    pub key: u32,
}

/// 24-bit hash of a device id, exact in f32; `device("id")` in effects matches it.
pub fn device_hash(id: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in id.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h & 0x00ff_ffff
}

/// A checked effect. Cheap to clone.
#[derive(Clone)]
pub struct Program(Arc<compile::Inner>);

impl std::fmt::Debug for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Program").field("name", &self.0.name).finish_non_exhaustive()
    }
}

/// Checks and compiles an effect; `keys` resolves names in `key("W")` to key codes.
pub fn compile(src: &Value, keys: &dyn Fn(&str) -> Option<u32>) -> Result<Program, Vec<Diag>> {
    compile::compile(src, keys).map(|i| Program(Arc::new(i)))
}

/// Every problem in an effect; empty when it compiles.
pub fn validate(src: &Value, keys: &dyn Fn(&str) -> Option<u32>) -> Vec<Diag> {
    compile(src, keys).err().unwrap_or_default()
}

impl Program {
    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn label(&self) -> &str {
        &self.0.label
    }

    pub fn description(&self) -> &str {
        &self.0.description
    }

    pub fn params(&self) -> &[ParamDef] {
        &self.0.params
    }

    pub fn defaults(&self) -> Map<String, Value> {
        self.0.params.iter().map(|p| (p.name.clone(), p.default.clone())).collect()
    }

    pub fn uses(&self) -> Uses {
        self.0.uses
    }

    /// Sensor names passed to `temp()`, for the host to read.
    pub fn sensors(&self) -> Vec<&str> {
        self.0.sensors.iter().map(|s| s.0.as_str()).collect()
    }

    pub fn has_particles(&self) -> bool {
        self.0.emitter.is_some()
    }

    /// Missing or invalid values fall back to defaults; numbers are clamped to range.
    pub fn instance(&self, values: &Map<String, Value>) -> Instance {
        Instance::new(self.0.clone(), values)
    }
}

/// A `cols` x `rows` grid of LEDs over the canvas, for previews and tests.
pub fn grid_leds(cols: u32, rows: u32, kind: u8) -> Vec<LedIn> {
    let device = device_hash("preview");
    let mut v = Vec::with_capacity((cols * rows) as usize);
    for r in 0..rows {
        for c in 0..cols {
            v.push(LedIn {
                x: (c as f32 + 0.5) / cols as f32,
                y: (r as f32 + 0.5) / rows as f32,
                index: r * cols + c,
                device,
                kind,
                key: 0,
            });
        }
    }
    v
}

/// Longest time `preview` simulates, in seconds.
pub const PREVIEW_MAX_SECONDS: f32 = 30.0;

/// Runs the effect from t = 0 in fixed 1/30 s frames and returns each LED's (rgb, alpha) at
/// each requested time, in the order given. `base` supplies every other input, held constant.
pub fn preview(
    program: &Program,
    values: &Map<String, Value>,
    leds: &[LedIn],
    times: &[f32],
    base: &FrameIn,
) -> Result<Vec<Vec<Pixel>>, String> {
    if times.is_empty() || times.len() > 64 {
        return Err("give 1 to 64 times".into());
    }
    if times.iter().any(|t| !(0.0..=PREVIEW_MAX_SECONDS).contains(t)) {
        return Err(format!("times must be between 0 and {PREVIEW_MAX_SECONDS} seconds"));
    }
    if leds.len() > 4096 {
        return Err("at most 4096 LEDs".into());
    }
    const STEP: f32 = 1.0 / 30.0;
    let frame_of = |t: f32| (t / STEP).round() as usize;
    let last = times.iter().map(|t| frame_of(*t)).max().unwrap_or(0);
    let mut inst = program.instance(values);
    let mut out = vec![Vec::new(); times.len()];
    let mut buf = Vec::new();
    for k in 0..=last {
        let f = FrameIn { t: k as f32 * STEP, dt: if k == 0 { 0.0 } else { STEP }, ..*base };
        inst.run(&f, leds, &mut buf).map_err(|e| format!("at {:.2} s: {e}", f.t))?;
        for (i, t) in times.iter().enumerate() {
            if frame_of(*t) == k {
                out[i] = buf.clone();
            }
        }
    }
    Ok(out)
}
