use std::collections::{BTreeMap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use crate::{Color, DeviceKind, Pass, Scratch, Spot};
use foxden_script::{FrameIn, Instance, LedIn, PressIn, Program};
use serde_json::{Map, Value};

/// Seconds a broken effect shows its fallback before it is tried again.
const RETRY: f32 = 5.0;
const FALLBACK: Color = Color(255, 106, 0);

/// Effects written in the effect language, ready to draw, and the errors they hit while running.
#[derive(Clone, Default)]
pub struct Scripts {
    programs: HashMap<String, Program>,
    errors: Arc<Mutex<BTreeMap<String, String>>>,
}

#[derive(Default)]
struct Live {
    instance: Option<Instance>,
    values: Map<String, Value>,
    leds: Vec<LedIn>,
    hashes: Vec<u32>,
    out: Vec<([u8; 3], f32)>,
    /// Time from which to try again after a failure.
    broken_until: Option<f32>,
}

pub fn kind_code(kind: DeviceKind) -> u8 {
    match kind {
        DeviceKind::Motherboard => 0,
        DeviceKind::Memory => 1,
        DeviceKind::Gpu => 2,
        DeviceKind::Keyboard => 3,
        DeviceKind::Mouse => 4,
        DeviceKind::Strip => 5,
        DeviceKind::Other => 6,
    }
}

impl Scripts {
    pub fn new(programs: impl IntoIterator<Item = Program>) -> Self {
        Scripts {
            programs: programs.into_iter().map(|p| (p.name().to_string(), p)).collect(),
            errors: Arc::default(),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Program> {
        self.programs.get(name)
    }

    /// The error each effect last stopped on while running.
    pub fn errors(&self) -> BTreeMap<String, String> {
        self.errors.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn failed(&self, name: &str, error: String) {
        let mut errors = self.errors.lock().unwrap_or_else(|e| e.into_inner());
        errors.insert(name.to_string(), error);
    }

    fn fine(&self, name: &str) {
        let mut errors = self.errors.lock().unwrap_or_else(|e| e.into_inner());
        if errors.contains_key(name) {
            errors.remove(name);
        }
    }

    /// Draws the custom effect `name`. A missing or failing one shows a slow amber pulse as the
    /// main effect and nothing as a layer, and is tried again a few seconds later.
    pub fn draw(
        &self,
        name: &str,
        params: &Map<String, Value>,
        scratch: &mut Scratch,
        pass: &Pass,
        layer: bool,
        out: &mut Vec<(Color, f32)>,
    ) {
        out.clear();
        let live = scratch.get::<Live>();
        let fallback = |out: &mut Vec<(Color, f32)>| {
            let c = FALLBACK.scale(0.15 + 0.15 * (pass.t * 1.5).sin());
            let a = if layer { 0.0 } else { 1.0 };
            out.extend(pass.covered.iter().map(|_| (c, a)));
        };
        let Some(program) = self.programs.get(name) else {
            fallback(out);
            return;
        };
        if live.broken_until.is_some_and(|until| pass.t < until && until - pass.t <= RETRY) {
            fallback(out);
            return;
        }
        match &mut live.instance {
            Some(inst) if live.broken_until.is_none() => {
                if live.values != *params {
                    inst.set_values(params);
                    live.values.clone_from(params);
                }
            }
            _ => {
                live.instance = Some(program.instance(params));
                live.values.clone_from(params);
            }
        }
        live.broken_until = None;
        let leds = pass.leds;
        if live.hashes.len() != leds.devices.len() {
            live.hashes = leds.devices.iter().map(|(id, _)| foxden_script::device_hash(id)).collect();
        }
        live.leds.clear();
        live.leds.extend(pass.covered.iter().map(|&i| {
            let (x, y) = leds.pos[i];
            LedIn {
                x,
                y,
                index: leds.index[i],
                device: live.hashes[leds.device[i] as usize],
                kind: kind_code(leds.kind[i]),
                key: match &leds.spot[i] {
                    Spot::Key(vk) => *vk,
                    Spot::Zone(keys) => keys.first().copied().unwrap_or(0),
                    Spot::None => 0,
                },
            }
        }));
        let inputs = pass.inputs;
        let presses: Vec<PressIn> = inputs
            .presses
            .iter()
            .map(|p| PressIn { x: p.x, y: p.y, age: p.age, hw: p.hw, hh: p.hh })
            .collect();
        let battery = crate::battery_level(&inputs.batteries, "");
        let frame = FrameIn {
            t: pass.t,
            dt: pass.dt,
            level: inputs.audio.level,
            bands: inputs.audio.bands,
            temps: &inputs.temperatures,
            battery: battery.map_or(f32::NAN, |b| b.percent),
            charging: battery.is_some_and(|b| b.charging),
            hour: inputs.hour,
            presses: &presses,
        };
        let Live { instance, leds: led_in, out: raw, .. } = &mut *live;
        let Some(inst) = instance.as_mut() else {
            return;
        };
        let ran = catch_unwind(AssertUnwindSafe(|| inst.run(&frame, led_in, raw)));
        let error = match ran {
            Ok(Ok(())) if raw.len() == pass.covered.len() => None,
            Ok(Ok(())) => Some("the effect drew the wrong number of LEDs".to_string()),
            Ok(Err(e)) => Some(e),
            Err(_) => Some("the effect stopped unexpectedly".to_string()),
        };
        if let Some(e) = error {
            self.failed(name, e);
            live.broken_until = Some(pass.t + RETRY);
            live.instance = None;
            fallback(out);
            return;
        }
        self.fine(name);
        out.extend(live.out.iter().map(|&([r, g, b], a)| {
            let a = if a.is_finite() { a.clamp(0.0, 1.0) } else { 0.0 };
            let c = Color(r, g, b);
            if layer { (c, a) } else { (Color::BLACK.lerp(c, a), 1.0) }
        }));
    }
}
