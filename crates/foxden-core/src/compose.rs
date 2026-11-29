use std::collections::HashMap;

use crate::effect::{along, smooth};
use crate::{
    Apps, Batteries, Blend, Color, Device, Effect, Inputs, Layer, LayerEffect, Leds, Mask, Pass,
    Post, Scratch, Scripts, Source, Spot, mix, paint,
};

#[derive(Clone, PartialEq)]
enum Tag {
    Effect(std::mem::Discriminant<Effect>, Option<String>),
    Post(std::mem::Discriminant<Post>),
}

struct Runtime {
    tag: Tag,
    scratch: Scratch,
    seen: bool,
}

/// What the canvas keeps from frame to frame: effect and layer state, the beat, modulation.
#[derive(Default)]
pub struct Memory {
    runtimes: HashMap<String, Runtime>,
    last_t: Option<f32>,
    beat_avg: f32,
    beat: f32,
    /// Each layer's average brightness last frame.
    means: Vec<f32>,
    eased: HashMap<usize, f32>,
}

/// Everything one frame is drawn from.
pub struct Scene<'a> {
    pub leds: &'a Leds,
    pub devices: &'a [&'a Device],
    /// Brightness of each device; 0 is not drawn.
    pub gains: &'a [f32],
    pub effect: &'a Effect,
    pub overrides: &'a HashMap<String, Effect>,
    pub layers: &'a [Layer],
    pub apps: &'a Apps,
    pub batteries: &'a Batteries,
    pub scripts: &'a Scripts,
}

fn tag_of(e: &Effect) -> Tag {
    let name = match e {
        Effect::Custom { name, .. } => Some(name.clone()),
        _ => None,
    };
    Tag::Effect(std::mem::discriminant(e), name)
}

fn scratch<'a>(runtimes: &'a mut HashMap<String, Runtime>, key: &str, tag: Tag) -> &'a mut Scratch {
    let rt = runtimes.entry(key.to_string()).or_insert_with(|| Runtime {
        tag: tag.clone(),
        scratch: Scratch::default(),
        seen: true,
    });
    if rt.tag != tag {
        rt.tag = tag;
        rt.scratch = Scratch::default();
    }
    rt.seen = true;
    &mut rt.scratch
}

fn draw_effect(
    runtimes: &mut HashMap<String, Runtime>,
    scripts: &Scripts,
    key: &str,
    effect: &Effect,
    pass: &Pass,
    layer: bool,
    out: &mut Vec<(Color, f32)>,
) {
    let scratch = scratch(runtimes, key, tag_of(effect));
    match effect {
        Effect::Custom { name, params } => scripts.draw(name, params, scratch, pass, layer, out),
        _ => effect.draw(scratch, pass, layer, out),
    }
}

fn flag(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

/// How much of a layer shows at LED `i`.
pub fn masked(mask: &Mask, invert: bool, leds: &Leds, i: usize) -> f32 {
    let (x, y) = leds.pos[i];
    let id = || leds.devices[leds.device[i] as usize].0.as_str();
    let w = match mask {
        Mask::None => 1.0,
        Mask::Region {
            rect: [rx, ry, rw, rh],
            feather,
        } => {
            let outside = (rx - x).max(x - (rx + rw)).max((ry - y).max(y - (ry + rh)));
            if *feather <= 1e-4 {
                flag(outside <= 0.0)
            } else {
                smooth((1.0 - outside / feather).clamp(0.0, 1.0))
            }
        }
        Mask::Gradient { angle, from, to } => {
            let d = along(x, y, *angle);
            if (to - from).abs() < 1e-4 {
                flag(d >= *from)
            } else {
                smooth(((d - from) / (to - from)).clamp(0.0, 1.0))
            }
        }
        Mask::Keys { keys } => match &leds.spot[i] {
            Spot::Key(vk) => flag(keys.contains(vk)),
            Spot::Zone(zone) => flag(zone.iter().any(|vk| keys.contains(vk))),
            Spot::None => 0.0,
        },
        Mask::Devices { devices } => flag(devices.iter().any(|d| d == id())),
        Mask::Leds { device, leds: list } => flag(device == id() && list.contains(&leds.index[i])),
    };
    if invert { 1.0 - w } else { w }
}

fn source_value(source: &Source, inputs: &Inputs, beat: f32, means: &[f32]) -> f32 {
    let v = match source {
        Source::Audio => inputs.audio.level,
        Source::Band { band } => inputs.audio.bands.get(*band).copied().unwrap_or(0.0),
        Source::Beat => beat,
        Source::Sensor { sensor, low, high } => {
            let temp = inputs.temperatures.get(sensor).copied().unwrap_or(f32::NAN);
            (temp - low) / (high - low)
        }
        Source::Layer { index } => means.get(*index).copied().unwrap_or(0.0),
        Source::Battery { device } => crate::battery_level(&inputs.batteries, device)
            .map_or(f32::NAN, |b| b.percent / 100.0),
    };
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
}

/// `effect` with its number parameter `name` set to `value`; `None` when it has no such number.
pub fn with_param(effect: &LayerEffect, name: &str, value: f32) -> Option<LayerEffect> {
    let mut v = serde_json::to_value(effect).ok()?;
    let has = v.get(name).is_some_and(serde_json::Value::is_number);
    let field = if has {
        v.get_mut(name)?
    } else {
        v.get_mut("params")?.get_mut(name)?
    };
    if !field.is_number() {
        return None;
    }
    *field = serde_json::json!(value);
    serde_json::from_value(v).ok()
}

impl Memory {
    /// The colour of every LED of `scene` at time `t`, before device brightness.
    pub fn compose(&mut self, scene: &Scene, t: f32, inputs: &Inputs) -> Vec<Color> {
        let dt = self.last_t.map_or(0.0, |last| (t - last).clamp(0.0, 0.1));
        self.last_t = Some(t);
        let level = inputs.audio.level;
        self.beat = (self.beat - dt * 4.0).max(0.0);
        if level > self.beat_avg * 1.35 + 0.04 && level > 0.08 {
            self.beat = 1.0;
        }
        self.beat_avg += (level - self.beat_avg) * (dt * 2.0).min(1.0);
        for rt in self.runtimes.values_mut() {
            rt.seen = false;
        }
        let leds = scene.leds;
        let mut buf = vec![Color::BLACK; leds.len()];
        let mut drawn = Vec::new();
        let mut main = Vec::new();
        for (d, device) in scene.devices.iter().enumerate() {
            if scene.gains[d] <= 0.0 {
                continue;
            }
            let Some(own) = scene.overrides.get(&device.id) else {
                main.extend(leds.range(d));
                continue;
            };
            let covered: Vec<usize> = leds.range(d).collect();
            let pass = Pass { leds, covered: &covered, t, dt, inputs };
            let key = format!("device:{}", device.id);
            draw_effect(&mut self.runtimes, scene.scripts, &key, own, &pass, false, &mut drawn);
            for (&i, &(c, _)) in covered.iter().zip(&drawn) {
                buf[i] = c;
            }
        }
        if !main.is_empty() {
            let pass = Pass { leds, covered: &main, t, dt, inputs };
            draw_effect(&mut self.runtimes, scene.scripts, "main", scene.effect, &pass, false, &mut drawn);
            for (&i, &(c, _)) in main.iter().zip(&drawn) {
                buf[i] = c;
            }
        }
        self.means.resize(scene.layers.len(), 0.0);
        let mut filtered = Vec::new();
        for (li, layer) in scene.layers.iter().enumerate() {
            let covered: Vec<usize> = if layer.live(scene.apps, scene.batteries) {
                (0..scene.devices.len())
                    .filter(|&d| scene.gains[d] > 0.0 && layer.covers(scene.devices[d]))
                    .flat_map(|d| leds.range(d))
                    .collect()
            } else {
                Vec::new()
            };
            if covered.is_empty() {
                self.means[li] = 0.0;
                self.eased.remove(&li);
                continue;
            }
            let mut opacity = layer.opacity.clamp(0.0, 1.0);
            let mut modulated = None;
            if let Some(m) = &layer.modulation {
                let target = source_value(&m.source, inputs, self.beat, &self.means);
                let v = self.eased.entry(li).or_insert(target);
                let k = if m.smooth <= 1e-3 { 1.0 } else { 1.0 - (-dt / m.smooth).exp() };
                *v += (target - *v) * k;
                let value = m.min + (m.max - m.min) * *v;
                if m.target == "opacity" {
                    opacity *= value.clamp(0.0, 1.0);
                } else {
                    modulated = with_param(&layer.effect, &m.target, value);
                }
            }
            let effect = modulated.as_ref().unwrap_or(&layer.effect);
            let weight = |i: usize| opacity * masked(&layer.mask, layer.mask_invert, leds, i);
            let pass = Pass { leds, covered: &covered, t, dt, inputs };
            let key = format!("layer:{li}");
            let mut lit = 0.0;
            let mut put = |buf: &mut Vec<Color>, i: usize, c: Color, k: f32, blend: Blend| {
                lit += k * (c.0 as f32 + c.1 as f32 + c.2 as f32) / 765.0;
                buf[i] = mix(buf[i], c, k, blend);
            };
            match effect {
                LayerEffect::Post(Post::KeyColours { map }) => {
                    let table = crate::key_table(map);
                    for &i in &covered {
                        if let Some(c) = paint(&leds.spot[i], &table) {
                            put(&mut buf, i, c, weight(i), layer.blend);
                        }
                    }
                }
                LayerEffect::Post(p) if p.is_filter() => {
                    let sc = scratch(&mut self.runtimes, &key, Tag::Post(std::mem::discriminant(p)));
                    p.filter(sc, &pass, &buf, &mut filtered);
                    for (&i, &c) in covered.iter().zip(&filtered) {
                        put(&mut buf, i, c, weight(i), layer.blend);
                    }
                }
                LayerEffect::Post(p) => {
                    let sc = scratch(&mut self.runtimes, &key, Tag::Post(std::mem::discriminant(p)));
                    p.draw(sc, &pass, &mut drawn);
                    for (&i, &(c, k)) in covered.iter().zip(&drawn) {
                        put(&mut buf, i, c, k * weight(i), layer.blend);
                    }
                }
                LayerEffect::Fill(e) => {
                    draw_effect(&mut self.runtimes, scene.scripts, &key, e, &pass, true, &mut drawn);
                    for (&i, &(c, k)) in covered.iter().zip(&drawn) {
                        put(&mut buf, i, c, k * weight(i), layer.blend);
                    }
                }
            }
            self.means[li] = lit / covered.len() as f32;
        }
        self.runtimes.retain(|_, rt| rt.seen);
        buf
    }
}
