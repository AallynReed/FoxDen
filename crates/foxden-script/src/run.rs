//! Running a compiled effect frame by frame.

use std::sync::Arc;

use serde_json::{Map, Value};

use crate::compile::{Code, Inner, PVal, Ty, field, param_value};
use crate::vm::{Ctx, RIPPLE_PER_PRESS, exec, hash32, mix_hash, pop3, slot, unit};
use crate::{DEFAULT_BUDGET, FrameIn, LedIn, MAX_PRESSES, Pixel, PressIn};

const GW: usize = 96;
const GH: usize = 48;
/// Seconds over which `press` falls from 1 to 0.
const PRESS_FADE: f32 = 1.0;
const NO_PRESS_AGE: f32 = 999.0;
const MAX_SIZE: f32 = 0.25;

/// A running effect: parameter values, per-LED state, particles and the beat detector.
#[derive(Clone)]
pub struct Instance {
    p: Arc<Inner>,
    env: Vec<f32>,
    stack: Vec<f32>,
    tmp: Vec<f32>,
    budget: u64,
    frame_no: u32,
    leds_len: usize,
    state: Vec<f32>,
    fresh: bool,
    parts: Vec<f32>,
    spawn_acc: f32,
    spawn_no: u32,
    grid: Vec<[f32; 4]>,
    beat: f32,
    avg: f32,
    prev_level: f32,
    since_beat: f32,
}

fn cost(c: &Code, presses: u64) -> u64 {
    c.cost.saturating_add(c.ripples.saturating_mul(presses * RIPPLE_PER_PRESS))
}

fn eval(code: &Code, env: &[f32], st: &mut Vec<f32>, ctx: &Ctx) -> [f32; 3] {
    exec(&code.ops, env, st, ctx);
    match code.ty {
        Ty::Num => {
            let v = st.pop().unwrap_or(0.0);
            [v, v, v]
        }
        Ty::Col => pop3(st),
    }
}

fn store(env: &mut [f32], slot: u16, ty: Ty, v: [f32; 3]) {
    let n = if ty == Ty::Col { 3 } else { 1 };
    let s = slot as usize;
    if let Some(d) = env.get_mut(s..s + n) {
        d.copy_from_slice(&v[..n]);
    }
}

fn finite3(c: [f32; 3]) -> bool {
    c.iter().all(|v| v.is_finite())
}

fn to_out(c: [f32; 3], a: f32) -> Pixel {
    if !finite3(c) || !a.is_finite() {
        return ([0; 3], 0.0);
    }
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    ([b(c[0]), b(c[1]), b(c[2])], a.clamp(0.0, 1.0))
}

fn black(out: &mut Vec<Pixel>, n: usize) {
    out.clear();
    out.resize(n, ([0; 3], 0.0));
}

/// Draws a soft disc into the grid; returns the cells visited.
fn splat(grid: &mut [[f32; 4]], px: f32, py: f32, r: f32, c: [f32; 3], a: f32) -> u64 {
    let rx = r.max(0.6 / GW as f32);
    let ry = r.max(0.6 / GH as f32);
    let x0 = ((px - rx) * GW as f32 - 0.5).ceil().max(0.0);
    let x1 = ((px + rx) * GW as f32 - 0.5).floor().min(GW as f32 - 1.0);
    let y0 = ((py - ry) * GH as f32 - 0.5).ceil().max(0.0);
    let y1 = ((py + ry) * GH as f32 - 0.5).floor().min(GH as f32 - 1.0);
    if !(x0 <= x1 && y0 <= y1) {
        return 0;
    }
    let (x0, x1, y0, y1) = (x0 as usize, x1 as usize, y0 as usize, y1 as usize);
    for gy in y0..=y1 {
        let dy = ((gy as f32 + 0.5) / GH as f32 - py) / ry;
        for gx in x0..=x1 {
            let dx = ((gx as f32 + 0.5) / GW as f32 - px) / rx;
            let d2 = dx * dx + dy * dy;
            if d2 >= 1.0 {
                continue;
            }
            let w = (1.0 - d2) * (1.0 - d2);
            let aa = (a * w).clamp(0.0, 1.0);
            if let Some(cell) = grid.get_mut(gy * GW + gx) {
                for k in 0..3 {
                    cell[k] = c[k] * aa + cell[k] * (1.0 - aa);
                }
                cell[3] = aa + cell[3] * (1.0 - aa);
            }
        }
    }
    ((x1 - x0 + 1) * (y1 - y0 + 1)) as u64
}

fn sample(grid: &[[f32; 4]], x: f32, y: f32) -> [f32; 4] {
    if !x.is_finite() || !y.is_finite() {
        return [0.0; 4];
    }
    let gx = (x * GW as f32 - 0.5).clamp(0.0, GW as f32 - 1.0);
    let gy = (y * GH as f32 - 0.5).clamp(0.0, GH as f32 - 1.0);
    let (ix, iy) = ((gx as usize).min(GW - 2), (gy as usize).min(GH - 2));
    let (fx, fy) = (gx - ix as f32, gy - iy as f32);
    let at = |x: usize, y: usize| grid.get(y * GW + x).copied().unwrap_or([0.0; 4]);
    let (a, b, c, d) = (at(ix, iy), at(ix + 1, iy), at(ix, iy + 1), at(ix + 1, iy + 1));
    let mut o = [0.0; 4];
    for k in 0..4 {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bot = c[k] + (d[k] - c[k]) * fx;
        o[k] = top + (bot - top) * fy;
    }
    o
}

impl Instance {
    pub(crate) fn new(p: Arc<Inner>, values: &Map<String, Value>) -> Instance {
        let mut i = Instance {
            env: vec![0.0; p.env_size],
            p,
            stack: Vec::with_capacity(64),
            tmp: Vec::new(),
            budget: DEFAULT_BUDGET,
            frame_no: 0,
            leds_len: 0,
            state: Vec::new(),
            fresh: true,
            parts: Vec::new(),
            spawn_acc: 0.0,
            spawn_no: 0,
            grid: Vec::new(),
            beat: 0.0,
            avg: 0.0,
            prev_level: 0.0,
            since_beat: 0.0,
        };
        i.set_values(values);
        i
    }

    /// Changes parameter values without resetting state or particles.
    pub fn set_values(&mut self, values: &Map<String, Value>) {
        let p = self.p.clone();
        for (def, &s) in p.params.iter().zip(&p.param_slots) {
            match param_value(def, values.get(&def.name)) {
                PVal::Num(v) => store(&mut self.env, s, Ty::Num, [v; 3]),
                PVal::Col(c) => store(&mut self.env, s, Ty::Col, c),
            }
        }
    }

    /// Sets the per-frame operation budget.
    pub fn set_budget(&mut self, ops: u64) {
        self.budget = ops;
    }

    /// Clears per-LED state and particles.
    pub fn reset(&mut self) {
        self.fresh = true;
        self.parts.clear();
        self.spawn_acc = 0.0;
        self.beat = 0.0;
    }

    /// Live particle count.
    pub fn particles(&self) -> usize {
        let nf = self.p.emitter.as_ref().map_or(1, |e| e.defaults.len().max(1));
        self.parts.len() / nf
    }

    /// Writes one (rgb 0..=255, alpha 0..=1) per LED. State is per LED slot and resets when
    /// `leds.len()` changes. On error `out` holds black at alpha 0 for every LED.
    pub fn run(&mut self, frame: &FrameIn, leds: &[LedIn], out: &mut Vec<Pixel>) -> Result<(), String> {
        let p = self.p.clone();
        let presses = &frame.presses[..frame.presses.len().min(MAX_PRESSES)];
        let np = presses.len() as u64;
        let nparts = self.particles() as u64;

        let mut led_cost = 12u64;
        for s in &p.state {
            led_cost = led_cost.saturating_add(cost(&s.init, np) + cost(&s.next, np));
        }
        for v in &p.vars {
            led_cost = led_cost.saturating_add(cost(&v.code, np));
        }
        led_cost = led_cost.saturating_add(cost(&p.color, np) + cost(&p.alpha, np));
        if p.need_press {
            led_cost = led_cost.saturating_add(np);
        }
        let mut total: u64 = p.lets.iter().map(|l| l.code.cost).sum();
        total = total.saturating_add(led_cost.saturating_mul(leds.len() as u64));
        if let Some(e) = &p.emitter {
            let per = e.update.iter().map(|u| u.code.cost).sum::<u64>()
                + e.alive.as_ref().map_or(0, |a| a.cost)
                + e.color.cost
                + e.alpha.cost
                + e.size.cost
                + 8;
            let spawn = e.spawn.iter().map(|s| s.code.cost).sum::<u64>() + 8;
            total = total
                .saturating_add(per.saturating_mul(nparts + e.max as u64))
                .saturating_add(spawn.saturating_mul(e.max as u64))
                .saturating_add(e.rate.cost + (GW * GH) as u64 / 8);
        }
        if total > self.budget {
            black(out, leds.len());
            return Err(format!(
                "effect `{}` needs about {total} operations this frame, over the budget of {}",
                p.name, self.budget
            ));
        }

        self.frame_no = self.frame_no.wrapping_add(1);
        let dt = if frame.dt.is_finite() { frame.dt.clamp(0.0, 0.5) } else { 0.0 };
        let level = if frame.level.is_finite() { frame.level.clamp(0.0, 1.0) } else { 0.0 };
        self.since_beat += dt;
        if level > self.avg * 1.35 + 0.04 && level > self.prev_level && self.since_beat > 0.2 {
            self.beat = 1.0;
            self.since_beat = 0.0;
        } else {
            self.beat *= (-dt * 6.0).exp();
        }
        self.avg += (level - self.avg) * (1.0 - (-dt * 2.0).exp());
        self.prev_level = level;

        let env = &mut self.env;
        let set = |env: &mut Vec<f32>, s: u16, v: f32| store(env, s, Ty::Num, [v; 3]);
        set(env, slot::T, if frame.t.is_finite() { frame.t } else { 0.0 });
        set(env, slot::DT, dt);
        set(env, slot::LEVEL, level);
        set(env, slot::BEAT, self.beat);
        set(env, slot::BATTERY, frame.battery);
        set(env, slot::CHARGING, if frame.charging { 1.0 } else { 0.0 });
        set(env, slot::HOUR, frame.hour);
        set(env, slot::PRESSES, presses.iter().filter(|p| p.age < 1.0).count() as f32);
        for (k, b) in frame.bands.iter().enumerate() {
            set(env, slot::BAND0 + k as u16, if b.is_finite() { b.clamp(0.0, 1.0) } else { 0.0 });
        }
        for (name, s) in &p.sensors {
            set(env, *s, frame.temps.get(name).copied().unwrap_or(f32::NAN));
        }
        for v in [slot::X, slot::Y, slot::INDEX, slot::DEVICE, slot::KIND, slot::KEY, slot::PRESS, slot::COVER] {
            set(env, v, 0.0);
        }
        set(env, slot::PRESS_AGE, NO_PRESS_AGE);

        let ctx = Ctx { seed: mix_hash(self.frame_no, 0x5eed), presses };
        for l in &p.lets {
            let v = eval(&l.code, env, &mut self.stack, &ctx);
            store(env, l.slot, l.code.ty, v);
        }

        if let Some(e) = &p.emitter {
            let nf = e.defaults.len();
            let base = e.base as usize;
            let mut used = total;
            // Update and cull existing particles.
            let mut keep = 0;
            let count = self.parts.len() / nf;
            for i in 0..count {
                let src = i * nf;
                env[base..base + nf].copy_from_slice(&self.parts[src..src + nf]);
                let id = env[base + field::SEED].to_bits();
                let ctx = Ctx { seed: mix_hash(self.frame_no, id), presses };
                self.tmp.clear();
                for u in &e.update {
                    let v = eval(&u.code, env, &mut self.stack, &ctx);
                    self.tmp.push(v[0]);
                }
                for (u, v) in e.update.iter().zip(&self.tmp) {
                    env[u.slot as usize] = *v;
                }
                env[base + field::LIFE] -= dt;
                env[base + field::AGE] += dt;
                let alive = e.alive.as_ref().is_none_or(|a| crate::vm::truthy(eval(a, env, &mut self.stack, &ctx)[0]));
                let (x, y) = (env[base + field::X], env[base + field::Y]);
                let ok = alive
                    && env[base + field::LIFE] > 0.0
                    && (-1.0..=2.0).contains(&x)
                    && (-1.0..=2.0).contains(&y)
                    && env[base + field::SIZE].is_finite();
                if ok {
                    let dst = keep * nf;
                    self.parts[dst..dst + nf].copy_from_slice(&env[base..base + nf]);
                    keep += 1;
                }
            }
            self.parts.truncate(keep * nf);

            // Spawn.
            let rate = eval(&e.rate, env, &mut self.stack, &ctx)[0];
            let rate = if rate.is_finite() { rate.clamp(0.0, 100_000.0) } else { 0.0 };
            self.spawn_acc = (self.spawn_acc + rate * dt).min(e.max as f32);
            let room = e.max.saturating_sub(keep);
            let n = (self.spawn_acc.floor() as usize).min(room);
            self.spawn_acc -= self.spawn_acc.floor();
            for _ in 0..n {
                self.spawn_no = self.spawn_no.wrapping_add(1);
                env[base..base + nf].copy_from_slice(&e.defaults);
                env[base + field::SEED] = unit(hash32(self.spawn_no.wrapping_mul(0x9e37_79b9) ^ 0xa5a5));
                let ctx = Ctx { seed: mix_hash(self.spawn_no, 0x51a7), presses };
                for s in &e.spawn {
                    let v = eval(&s.code, env, &mut self.stack, &ctx);
                    env[s.slot as usize] = v[0];
                }
                if env[base..base + nf].iter().all(|v| v.is_finite()) {
                    self.parts.extend_from_slice(&env[base..base + nf]);
                }
            }

            // Draw into the grid.
            self.grid.clear();
            self.grid.resize(GW * GH, [0.0; 4]);
            for i in 0..self.parts.len() / nf {
                let src = i * nf;
                env[base..base + nf].copy_from_slice(&self.parts[src..src + nf]);
                let id = env[base + field::SEED].to_bits();
                let ctx = Ctx { seed: mix_hash(self.frame_no, id ^ 0xd7a3), presses };
                let c = eval(&e.color, env, &mut self.stack, &ctx);
                let a = eval(&e.alpha, env, &mut self.stack, &ctx)[0];
                let r = eval(&e.size, env, &mut self.stack, &ctx)[0];
                if !finite3(c) || !a.is_finite() || !r.is_finite() || a <= 0.0 || r <= 0.0 {
                    continue;
                }
                let c = [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)];
                let (x, y) = (env[base + field::X], env[base + field::Y]);
                used = used.saturating_add(splat(&mut self.grid, x, y, r.min(MAX_SIZE), c, a.min(1.0)));
            }
            if used > self.budget {
                black(out, leds.len());
                return Err(format!("effect `{}` went over the budget of {} operations drawing particles", p.name, self.budget));
            }
        }

        if leds.len() != self.leds_len || self.fresh {
            self.leds_len = leds.len();
            self.state.clear();
            self.state.resize(leds.len() * p.state_width, 0.0);
            self.fresh = true;
        }
        let sw = p.state_width;
        let sb = p.state_base as usize;
        out.clear();
        out.reserve(leds.len());
        for (i, led) in leds.iter().enumerate() {
            set(env, slot::X, led.x);
            set(env, slot::Y, led.y);
            set(env, slot::INDEX, led.index as f32);
            set(env, slot::DEVICE, led.device as f32);
            set(env, slot::KIND, led.kind as f32);
            set(env, slot::KEY, led.key as f32);
            if p.need_press {
                let (mut pr, mut age) = (0.0f32, NO_PRESS_AGE);
                for q in presses {
                    if covers(q, led) {
                        pr = pr.max((1.0 - q.age / PRESS_FADE).clamp(0.0, 1.0));
                        age = age.min(q.age.max(0.0));
                    }
                }
                set(env, slot::PRESS, pr);
                set(env, slot::PRESS_AGE, age);
            }
            let under = if p.emitter.is_some() { sample(&self.grid, led.x, led.y) } else { [0.0; 4] };
            set(env, slot::COVER, under[3].clamp(0.0, 1.0));
            let ctx = Ctx { seed: mix_hash(self.frame_no, i as u32), presses };

            if sw > 0 {
                let mine = &mut self.state[i * sw..i * sw + sw];
                env[sb..sb + sw].copy_from_slice(mine);
                if self.fresh {
                    for s in &p.state {
                        let v = eval(&s.init, env, &mut self.stack, &ctx);
                        let v = if finite3(v) { v } else { [0.0; 3] };
                        store(env, s.slot, s.init.ty, v);
                    }
                }
                self.tmp.clear();
                for s in &p.state {
                    let mut v = eval(&s.next, env, &mut self.stack, &ctx);
                    if !finite3(v) {
                        v = eval(&s.init, env, &mut self.stack, &ctx);
                        if !finite3(v) {
                            v = [0.0; 3];
                        }
                    }
                    self.tmp.extend_from_slice(&v);
                }
                for (k, s) in p.state.iter().enumerate() {
                    let v = [self.tmp[k * 3], self.tmp[k * 3 + 1], self.tmp[k * 3 + 2]];
                    store(env, s.slot, s.init.ty, v);
                }
                mine.copy_from_slice(&env[sb..sb + sw]);
            }
            for v in &p.vars {
                let x = eval(&v.code, env, &mut self.stack, &ctx);
                store(env, v.slot, v.code.ty, x);
            }
            let bg = eval(&p.color, env, &mut self.stack, &ctx);
            let ba = eval(&p.alpha, env, &mut self.stack, &ctx)[0];
            if p.emitter.is_none() {
                out.push(to_out(bg, ba));
                continue;
            }
            if !finite3(bg) || !ba.is_finite() {
                out.push(([0; 3], 0.0));
                continue;
            }
            let ba = ba.clamp(0.0, 1.0);
            let pa = under[3].clamp(0.0, 1.0);
            let a = pa + ba * (1.0 - pa);
            let c = if a > 1e-6 {
                let k = ba * (1.0 - pa);
                [(under[0] + bg[0] * k) / a, (under[1] + bg[1] * k) / a, (under[2] + bg[2] * k) / a]
            } else {
                bg
            };
            out.push(to_out(c, a));
        }
        self.fresh = false;
        Ok(())
    }
}

fn covers(q: &PressIn, led: &LedIn) -> bool {
    (led.x - q.x).abs() <= q.hw && (led.y - q.y).abs() <= q.hh
}
