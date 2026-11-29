use crate::effect::smooth;
use crate::{Color, Colors, Leds, Particles, Pass, Scratch};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Snow,
    Rain,
    Embers,
    Fireflies,
    Meteors,
    Bubbles,
}

/// The most particles any style keeps.
pub const CAP: usize = 160;
/// Splat grid over the canvas; cells are square on a 2:1 canvas.
const GW: usize = 96;
const GH: usize = 48;
/// Snow pile columns, the same as `Leds::floor`.
const COLS: usize = 64;
const PILE_MAX: f32 = 0.15;
const SNOW: Color = Color(230, 236, 255);

#[derive(Clone, Copy, Debug, Default)]
struct Bit {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    size: f32,
    bright: f32,
    hue: f32,
    phase: f32,
    freq: f32,
    /// Below 0 while it waits to appear.
    age: f32,
    life: f32,
    /// Seconds since it popped or splashed, below 0 before.
    pop: f32,
    /// Bubbles: height where it pops. Fireflies: heading.
    aux: f32,
    /// Fireflies: turn rate.
    turn: f32,
}

#[derive(Default)]
struct Swarm {
    rng: Rng,
    started: bool,
    budget: f32,
    bits: Vec<Bit>,
    pile: Vec<f32>,
    grid: Vec<[f32; 4]>,
}

#[derive(Default)]
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1 << 24) as f32
    }

    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

/// `v` held to `lo..=hi`, with NaN as 0 (or the nearest end).
fn num(v: f32, lo: f32, hi: f32) -> f32 {
    if v.is_nan() { 0.0f32.clamp(lo, hi) } else { v.clamp(lo, hi) }
}

struct Knobs {
    density: f32,
    lo: f32,
    hi: f32,
    size: f32,
    drift: f32,
    wobble: f32,
    settle: bool,
}

impl Knobs {
    fn new(p: &Particles) -> Self {
        let (a, b) = (num(p.min_speed, 0.0, 5.0), num(p.max_speed, 0.0, 5.0));
        Knobs {
            density: num(p.density, 0.0, 1.0),
            lo: a.min(b),
            hi: a.max(b),
            size: num(p.size, 0.003, 0.3),
            drift: num(p.drift, -3.0, 3.0),
            wobble: num(p.wobble, 0.0, 3.0),
            settle: p.settle,
        }
    }
}

impl Style {
    /// Particles at full density.
    fn most(self) -> usize {
        match self {
            Style::Snow => 120,
            Style::Rain => 160,
            Style::Embers => 90,
            Style::Fireflies => 40,
            Style::Meteors => 10,
            Style::Bubbles => 30,
        }
    }

    /// Rough seconds a particle lives, to pace spawning.
    fn lifetime(self, k: &Knobs) -> f32 {
        let speed = ((k.lo + k.hi) * 0.5).max(0.02);
        let t = match self {
            Style::Snow | Style::Rain => 1.1 / speed,
            Style::Bubbles => 0.7 / speed,
            Style::Embers => 2.75,
            Style::Fireflies => 14.0,
            Style::Meteors => 3.5,
        };
        t.clamp(0.2, 60.0)
    }

    fn spawn(self, k: &Knobs, rng: &mut Rng, first: bool) -> Bit {
        let size = k.size * rng.between(0.6, 1.4);
        let speed = rng.between(k.lo, k.hi);
        let mut b = Bit {
            x: rng.next(),
            size,
            bright: rng.between(0.55, 1.0),
            hue: rng.next(),
            phase: rng.next() * TAU,
            freq: rng.between(0.8, 2.5),
            pop: -1.0,
            life: 60.0,
            ..Bit::default()
        };
        match self {
            Style::Snow | Style::Rain => {
                b.y = if first { rng.between(-0.1, 0.9) } else { -size - rng.next() * 0.15 };
                b.vy = speed.max(if self == Style::Rain { 0.05 } else { 0.01 });
                b.vx = k.drift * if self == Style::Rain { 0.3 } else { 0.2 };
            }
            Style::Embers => {
                b.y = if first { rng.between(0.3, 1.05) } else { 1.0 + rng.next() * 0.05 };
                b.vy = -speed.max(0.01);
                b.life = rng.between(1.5, 4.0);
                if first {
                    b.age = rng.next() * b.life * 0.8;
                }
            }
            Style::Fireflies => {
                b.y = rng.next();
                b.vy = speed;
                b.aux = rng.next() * TAU;
                b.life = rng.between(8.0, 20.0);
                b.age = if first { rng.next() * b.life } else { 0.0 };
            }
            Style::Meteors => {
                let a = rng.between(0.45, 0.75);
                let sign = if k.drift < 0.0 { -1.0 } else { 1.0 };
                b.vx = sign * a.cos() * speed.max(0.1) * 0.5;
                b.vy = a.sin() * speed.max(0.1);
                b.x = if sign > 0.0 { rng.between(-0.4, 0.9) } else { rng.between(0.1, 1.4) };
                b.y = -0.05;
                b.life = 10.0;
                b.age = -rng.between(0.0, 4.0);
                if first && rng.next() < 0.5 {
                    let s = rng.between(0.1, 0.9);
                    b.x += b.vx * s / b.vy;
                    b.y += s;
                    b.age = 0.0;
                }
            }
            Style::Bubbles => {
                b.y = if first { rng.between(0.2, 1.1) } else { 1.0 + size };
                b.vy = -speed.max(0.01);
                b.aux = rng.between(-0.05, 0.6);
            }
        }
        b
    }
}

fn floor_at(leds: &Leds, x: f32) -> f32 {
    if leds.is_empty() { 1.0 } else { leds.floor(x) }
}

fn column(x: f32) -> usize {
    ((x.clamp(0.0, 0.9999) * COLS as f32) as usize).min(COLS - 1)
}

/// Where a snowflake or bubble is drawn, with its wobble.
fn swayed(b: &Bit, wobble: f32) -> f32 {
    b.x + wobble * 0.02 * (b.phase + b.age * b.freq).sin()
}

/// Moves one particle on by `dt`; false when it is gone.
fn step(style: Style, b: &mut Bit, k: &Knobs, dt: f32, rng: &mut Rng, leds: &Leds, pile: &mut [f32]) -> bool {
    b.age += dt;
    if b.age < 0.0 {
        return true;
    }
    let alive = match style {
        Style::Snow => {
            b.y += b.vy * dt;
            b.x = (b.x + b.vx * dt).rem_euclid(1.0);
            let x = swayed(b, k.wobble).clamp(0.0, 1.0);
            let col = column(x);
            if k.settle && b.y >= floor_at(leds, x) - pile[col] {
                pile[col] = (pile[col] + b.size * 0.5).min(PILE_MAX);
                false
            } else {
                b.y <= 1.0 + b.size * 2.0
            }
        }
        Style::Rain => {
            if b.pop >= 0.0 {
                b.pop += dt;
                b.pop < 0.18
            } else {
                b.y += b.vy * dt;
                b.x = (b.x + b.vx * dt).rem_euclid(1.0);
                let floor = floor_at(leds, b.x);
                if k.settle && b.y >= floor {
                    b.y = floor;
                    b.pop = 0.0;
                }
                b.y <= 1.1
            }
        }
        Style::Embers => {
            b.y += b.vy * dt;
            let sway = k.wobble * 0.08 * (b.phase + b.age * b.freq).sin();
            b.x = (b.x + (k.drift * 0.1 + sway) * dt).rem_euclid(1.0);
            b.age < b.life && b.y > -0.1
        }
        Style::Fireflies => {
            b.turn += (rng.next() - 0.5) * 8.0 * (0.3 + k.wobble) * dt;
            b.turn *= (1.0 - dt).max(0.0);
            b.aux += b.turn * dt;
            b.x += (b.aux.cos() * b.vy * 0.5 + k.drift * 0.1) * dt;
            b.y += b.aux.sin() * b.vy * dt;
            if b.x < 0.0 || b.x > 1.0 {
                b.x = if b.x < 0.0 { -b.x } else { 2.0 - b.x };
                b.aux = PI - b.aux;
            }
            if b.y < 0.0 || b.y > 1.0 {
                b.y = if b.y < 0.0 { -b.y } else { 2.0 - b.y };
                b.aux = -b.aux;
            }
            b.x = b.x.clamp(0.0, 1.0);
            b.y = b.y.clamp(0.0, 1.0);
            b.age < b.life
        }
        Style::Meteors => {
            b.x += b.vx * dt;
            b.y += b.vy * dt;
            b.y < 1.6 && b.x > -0.8 && b.x < 1.8
        }
        Style::Bubbles => {
            if b.pop >= 0.0 {
                b.pop += dt;
                b.pop < 0.2
            } else {
                b.y += b.vy * dt;
                b.x = (b.x + k.drift * 0.1 * dt).rem_euclid(1.0);
                if b.y < b.aux {
                    b.pop = 0.0;
                }
                true
            }
        }
    };
    alive && b.age < 120.0 && b.x.is_finite() && b.y.is_finite()
}

/// Adds a soft shape centred on `cx`, `cy` (in cells) to the grid.
#[allow(clippy::too_many_arguments)]
fn splat(
    grid: &mut [[f32; 4]],
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    c: Color,
    k: f32,
    shape: impl Fn(f32) -> f32,
) {
    if k.is_nan() || k <= 0.0 || !cx.is_finite() || !cy.is_finite() {
        return;
    }
    let (rx, ry) = (rx.max(0.8), ry.max(0.8));
    let xa = (cx - rx - 0.5).ceil().max(0.0);
    let xb = (cx + rx - 0.5).floor().min(GW as f32 - 1.0);
    let ya = (cy - ry - 0.5).ceil().max(0.0);
    let yb = (cy + ry - 0.5).floor().min(GH as f32 - 1.0);
    if xa > xb || ya > yb {
        return;
    }
    let col = [c.0 as f32, c.1 as f32, c.2 as f32];
    for gy in ya as usize..=yb as usize {
        let dy = (gy as f32 + 0.5 - cy) / ry;
        for gx in xa as usize..=xb as usize {
            let d = ((gx as f32 + 0.5 - cx) / rx).hypot(dy);
            if d < 1.0 {
                let w = k * shape(d);
                let cell = &mut grid[gy * GW + gx];
                cell[0] += col[0] * w;
                cell[1] += col[1] * w;
                cell[2] += col[2] * w;
                cell[3] += w;
            }
        }
    }
}

/// Adds a streak from the tail to the head (in cells), brightest at the head.
fn streak(grid: &mut [[f32; 4]], head: (f32, f32), tail: (f32, f32), width: f32, c: Color, k: f32, fall: f32) {
    let ends = [head.0, head.1, tail.0, tail.1];
    if k.is_nan() || k <= 0.0 || !ends.iter().all(|v| v.is_finite()) {
        return;
    }
    let w = width.max(0.7);
    let xa = (head.0.min(tail.0) - w - 0.5).ceil().max(0.0);
    let xb = (head.0.max(tail.0) + w - 0.5).floor().min(GW as f32 - 1.0);
    let ya = (head.1.min(tail.1) - w - 0.5).ceil().max(0.0);
    let yb = (head.1.max(tail.1) + w - 0.5).floor().min(GH as f32 - 1.0);
    if xa > xb || ya > yb {
        return;
    }
    let (sx, sy) = (head.0 - tail.0, head.1 - tail.1);
    let len2 = (sx * sx + sy * sy).max(1e-6);
    let col = [c.0 as f32, c.1 as f32, c.2 as f32];
    for gy in ya as usize..=yb as usize {
        let py = gy as f32 + 0.5 - tail.1;
        for gx in xa as usize..=xb as usize {
            let px = gx as f32 + 0.5 - tail.0;
            let u = ((px * sx + py * sy) / len2).clamp(0.0, 1.0);
            let d = (px - sx * u).hypot(py - sy * u) / w;
            if d < 1.0 {
                let v = k * smooth(1.0 - d) * u.powf(fall);
                let cell = &mut grid[gy * GW + gx];
                cell[0] += col[0] * v;
                cell[1] += col[1] * v;
                cell[2] += col[2] * v;
                cell[3] += v;
            }
        }
    }
}

fn tint(p: &Particles, b: &Bit, life: f32) -> Color {
    match p.colors {
        Colors::Single => p.color,
        Colors::FadeToSecond => p.color.lerp(p.second, life),
        Colors::Rainbow | Colors::Random => Color::hsv(b.hue, 1.0, 1.0),
        Colors::ByPosition => Color::hsv(b.x, 1.0, 1.0),
    }
}

fn paint(style: Style, p: &Particles, k: &Knobs, b: &Bit, leds: &Leds, grid: &mut [[f32; 4]]) {
    if b.age < 0.0 {
        return;
    }
    let cells = |x: f32, y: f32| (x * GW as f32, y * GH as f32);
    let r = b.size * GH as f32;
    let life = match style {
        Style::Snow | Style::Rain | Style::Meteors => b.y.clamp(0.0, 1.0),
        Style::Bubbles => (1.0 - b.y).clamp(0.0, 1.0),
        Style::Embers | Style::Fireflies => (b.age / b.life).clamp(0.0, 1.0),
    };
    let c = tint(p, b, life);
    match style {
        Style::Snow => {
            let (cx, cy) = cells(swayed(b, k.wobble), b.y);
            splat(grid, cx, cy, r, r, c, b.bright, |d| smooth(1.0 - d));
        }
        Style::Rain if b.pop >= 0.0 => {
            let (cx, cy) = cells(b.x, floor_at(leds, b.x));
            let spread = 0.8 + b.pop * 14.0;
            splat(grid, cx, cy, spread, 0.8, c, b.bright * (1.0 - b.pop / 0.18), |d| 1.0 - d);
        }
        Style::Rain => {
            let head = cells(b.x, b.y);
            let len = (0.03 + b.vy * 0.04 + b.size).min(0.4) * GH as f32;
            let (dx, dy) = (b.vx * GW as f32, b.vy * GH as f32);
            let n = dx.hypot(dy).max(1e-4);
            let tail = (head.0 - dx / n * len, head.1 - dy / n * len);
            streak(grid, head, tail, r * 0.4, c, b.bright * 0.9, 0.6);
        }
        Style::Embers => {
            let (cx, cy) = cells(b.x, b.y);
            let flicker = 0.65
                + 0.35 * (b.age * b.freq * 7.0 + b.phase).sin() * (b.age * b.freq * 3.1 + b.phase * 2.0).sin();
            let fade = (1.0 - life).powf(1.5) * (b.age * 4.0).min(1.0);
            splat(grid, cx, cy, r * 0.6, r * 0.6, c, b.bright * flicker * fade, |d| smooth(1.0 - d));
        }
        Style::Fireflies => {
            let (cx, cy) = cells(b.x, b.y);
            let s = (b.phase + b.age * b.freq * 1.5).sin();
            let pulse = smooth(((s - 0.2) / 0.8).clamp(0.0, 1.0));
            let ends = b.age.min(b.life - b.age).clamp(0.0, 1.0);
            splat(grid, cx, cy, r * 1.2, r * 1.2, c, b.bright * pulse * ends, |d| (1.0 - d) * (1.0 - d));
        }
        Style::Meteors => {
            let head = cells(b.x, b.y);
            let len = (0.18 + b.size * 4.0).min(0.6) * GH as f32;
            let (dx, dy) = (b.vx * GW as f32, b.vy * GH as f32);
            let n = dx.hypot(dy).max(1e-4);
            let tail = (head.0 - dx / n * len, head.1 - dy / n * len);
            streak(grid, head, tail, r * 0.5, c, b.bright, 2.0);
        }
        Style::Bubbles => {
            let (cx, cy) = cells(swayed(b, k.wobble), b.y);
            let (r, k) = if b.pop >= 0.0 {
                (r * (1.0 + b.pop * 4.0), b.bright * 1.5 * (1.0 - b.pop / 0.2))
            } else {
                (r, b.bright * 0.8)
            };
            let ring = |d: f32| smooth((1.0 - (d - 0.75).abs() / 0.3).clamp(0.0, 1.0)) + 0.15;
            splat(grid, cx, cy, r, r, c, k, ring);
        }
    }
}

/// The grid's colour and coverage at canvas `x`, `y`.
fn sample(grid: &[[f32; 4]], x: f32, y: f32) -> [f32; 4] {
    let gx = num(x * GW as f32 - 0.5, 0.0, GW as f32 - 1.0);
    let gy = num(y * GH as f32 - 0.5, 0.0, GH as f32 - 1.0);
    let (ix, iy) = ((gx as usize).min(GW - 2), (gy as usize).min(GH - 2));
    let (fx, fy) = (gx - ix as f32, gy - iy as f32);
    let at = |cx: usize, cy: usize| grid[cy * GW + cx];
    let (a, b, c, d) = (at(ix, iy), at(ix + 1, iy), at(ix, iy + 1), at(ix + 1, iy + 1));
    let mut out = [0.0; 4];
    for i in 0..4 {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        out[i] = top + (bottom - top) * fy;
    }
    out
}

/// The particles' colour and coverage at each LED of `pass`.
pub fn draw(style: Style, p: &Particles, scratch: &mut Scratch, pass: &Pass, out: &mut Vec<(Color, f32)>) {
    let k = Knobs::new(p);
    let Swarm { rng, started, budget, bits, pile, grid } = scratch.get::<Swarm>();
    let target = ((k.density * style.most() as f32).round() as usize).min(CAP);
    pile.resize(COLS, 0.0);
    if !*started {
        *started = true;
        rng.0 = 0x2545_F491;
        bits.extend((0..target).map(|_| style.spawn(&k, rng, true)));
    }
    let dt = if pass.dt.is_finite() { pass.dt.clamp(0.0, 0.1) } else { 0.0 };
    let leds = pass.leds;
    if dt > 0.0 {
        bits.retain_mut(|b| step(style, b, &k, dt, rng, leds, pile));
        *budget = (*budget + dt * target as f32 / style.lifetime(&k) * 1.5).min(target as f32);
        while bits.len() < target && *budget >= 1.0 {
            *budget -= 1.0;
            bits.push(style.spawn(&k, rng, false));
        }
        if style == Style::Snow && k.settle {
            let mut old = [0.0; COLS];
            old.copy_from_slice(pile);
            let ease = (dt * 0.8).min(1.0);
            for (i, h) in pile.iter_mut().enumerate() {
                let side = (old[i.saturating_sub(1)] + old[(i + 1).min(COLS - 1)]) * 0.5;
                *h += (side - *h) * ease;
                *h = (*h - dt * (0.0005 + *h * 0.02)).max(0.0);
            }
        }
    }
    if style != Style::Snow || !k.settle {
        pile.fill(0.0);
    }
    grid.clear();
    grid.resize(GW * GH, [0.0; 4]);
    for b in bits.iter() {
        paint(style, p, &k, b, leds, grid);
    }
    let piled = pile.iter().any(|&h| h > 0.002);
    out.extend(pass.covered.iter().map(|&i| {
        let (x, y) = leds.pos[i];
        let [r, g, bl, a] = sample(grid, x, y);
        let pa = a.clamp(0.0, 1.0);
        let pc = if a > 1e-4 {
            let ch = |v: f32| (v / a).round().clamp(0.0, 255.0) as u8;
            Color(ch(r), ch(g), ch(bl))
        } else {
            Color::BLACK
        };
        if !piled {
            return (pc, pa);
        }
        let h = pile[column(x)];
        let top = floor_at(leds, x) - h;
        let qa = smooth(((y - top) / 0.02 + 0.5).clamp(0.0, 1.0)) * (h / 0.01).min(1.0);
        let total = pa + qa * (1.0 - pa);
        if total <= 1e-4 {
            return (Color::BLACK, 0.0);
        }
        (SNOW.lerp(pc, pa / total), total)
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Device, DeviceKind, Inputs};

    fn leds() -> Leds {
        let d = Device::grid("a", "A", DeviceKind::Keyboard, [0.0, 0.0, 1.0, 1.0], 30, 20);
        Leds::build([(&d, &[][..])].into_iter())
    }

    fn style_of(style: Style) -> Particles {
        let e = crate::Effect::catalog()
            .into_iter()
            .find(|i| i.default.particles().is_some_and(|(s, _)| s == style))
            .unwrap()
            .default;
        e.particles().unwrap().1.clone()
    }

    const ALL: [Style; 6] = [
        Style::Snow,
        Style::Rain,
        Style::Embers,
        Style::Fireflies,
        Style::Meteors,
        Style::Bubbles,
    ];

    fn run(
        style: Style,
        p: &Particles,
        leds: &Leds,
        frames: usize,
        dt: f32,
        scratch: &mut Scratch,
    ) -> Vec<(Color, f32)> {
        let covered: Vec<usize> = (0..leds.len()).collect();
        let inputs = Inputs::default();
        let mut out = Vec::new();
        for f in 0..frames {
            let dt = if f == 0 { 0.0 } else { dt };
            let pass = Pass { leds, covered: &covered, t: f as f32 * dt, dt, inputs: &inputs };
            out.clear();
            draw(style, p, scratch, &pass, &mut out);
        }
        out
    }

    #[test]
    fn particles_spawn_light_leds_and_stay_under_the_cap() {
        let leds = leds();
        for style in ALL {
            let mut p = style_of(style);
            p.density = 1.0;
            p.size = 0.3;
            let mut scratch = Scratch::default();
            let out = run(style, &p, &leds, 200, 1.0 / 30.0, &mut scratch);
            let swarm = scratch.get::<Swarm>();
            assert!(!swarm.bits.is_empty() && swarm.bits.len() <= CAP, "{style:?}");
            assert!(out.iter().any(|o| o.1 > 0.2), "{style:?}");
            assert_eq!(out.len(), leds.len());
        }
    }

    #[test]
    fn density_zero_draws_nothing() {
        let leds = leds();
        for style in ALL {
            let mut p = style_of(style);
            p.density = 0.0;
            let mut scratch = Scratch::default();
            let out = run(style, &p, &leds, 100, 1.0 / 30.0, &mut scratch);
            assert!(scratch.get::<Swarm>().bits.is_empty());
            assert!(out.iter().all(|o| o.1 == 0.0), "{style:?}");
        }
    }

    #[test]
    fn each_style_moves_the_right_way() {
        let leds = leds();
        let ways = [
            (Style::Snow, true),
            (Style::Rain, true),
            (Style::Meteors, true),
            (Style::Embers, false),
            (Style::Bubbles, false),
        ];
        for (style, down) in ways {
            let mut p = style_of(style);
            p.settle = false;
            let mut scratch = Scratch::default();
            run(style, &p, &leds, 60, 1.0 / 30.0, &mut scratch);
            let before = scratch.get::<Swarm>().bits.clone();
            let covered: Vec<usize> = (0..leds.len()).collect();
            let inputs = Inputs::default();
            let pass = Pass { leds: &leds, covered: &covered, t: 3.0, dt: 1.0 / 30.0, inputs: &inputs };
            draw(style, &p, &mut scratch, &pass, &mut Vec::new());
            let after = &scratch.get::<Swarm>().bits;
            let (mut right, mut moved) = (0, 0);
            for a in after {
                if let Some(b) = before.iter().find(|b| b.phase == a.phase && b.hue == a.hue && b.age >= 0.0)
                    && a.y != b.y
                {
                    moved += 1;
                    right += ((a.y > b.y) == down) as u32;
                }
            }
            assert!(moved > 0 && right == moved, "{style:?} {right}/{moved}");
        }
    }

    #[test]
    fn fireflies_wander_inside_the_canvas() {
        let leds = leds();
        let p = style_of(Style::Fireflies);
        let mut scratch = Scratch::default();
        run(Style::Fireflies, &p, &leds, 300, 1.0 / 30.0, &mut scratch);
        let bits = &scratch.get::<Swarm>().bits;
        assert!(!bits.is_empty());
        assert!(bits.iter().all(|b| (0.0..=1.0).contains(&b.x) && (0.0..=1.0).contains(&b.y)));
    }

    #[test]
    fn snow_piles_up_on_the_floor_and_melts_without_settle() {
        let leds = leds();
        let mut p = style_of(Style::Snow);
        p.settle = true;
        p.density = 1.0;
        let mut scratch = Scratch::default();
        let out = run(Style::Snow, &p, &leds, 900, 1.0 / 30.0, &mut scratch);
        let top = scratch.get::<Swarm>().pile.iter().cloned().fold(0.0, f32::max);
        assert!(top > 0.01, "{top}");
        let bottom = (leds.len() - 30..leds.len()).filter(|&i| out[i].1 > 0.5).count();
        assert!(bottom > 15, "{bottom}");
        p.settle = false;
        run(Style::Snow, &p, &leds, 2, 1.0 / 30.0, &mut scratch);
        assert!(scratch.get::<Swarm>().pile.iter().all(|&h| h == 0.0));
    }

    #[test]
    fn rain_splashes_with_settle() {
        let leds = leds();
        let mut p = style_of(Style::Rain);
        p.settle = true;
        let mut scratch = Scratch::default();
        let mut splashed = false;
        for _ in 0..10 {
            run(Style::Rain, &p, &leds, 10, 1.0 / 30.0, &mut scratch);
            splashed |= scratch.get::<Swarm>().bits.iter().any(|b| b.pop >= 0.0);
        }
        assert!(splashed);
    }

    #[test]
    fn odd_values_never_panic() {
        let leds = leds();
        let empty = Leds::default();
        let inputs = Inputs::default();
        for style in ALL {
            for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0e30, 1.0e30, 0.0] {
                let mut p = style_of(style);
                p.density = v;
                p.min_speed = v;
                p.max_speed = -v;
                p.size = v;
                p.drift = v;
                p.wobble = v;
                p.settle = true;
                let mut scratch = Scratch::default();
                let out = run(style, &p, &leds, 30, 1.0 / 30.0, &mut scratch);
                assert!(scratch.get::<Swarm>().bits.len() <= CAP);
                assert_eq!(out.len(), leds.len());
                for dt in [0.0, f32::NAN, f32::INFINITY, -1.0, 5.0] {
                    for (l, covered) in [(&leds, &[0usize, 599][..]), (&empty, &[][..])] {
                        let pass = Pass { leds: l, covered, t: 1.0, dt, inputs: &inputs };
                        let mut out = Vec::new();
                        draw(style, &p, &mut scratch, &pass, &mut out);
                        assert_eq!(out.len(), covered.len());
                        assert!(out.iter().all(|o| (0.0..=1.0).contains(&o.1)));
                    }
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn frame_cost_for_600_leds() {
        let leds = leds();
        let covered: Vec<usize> = (0..leds.len()).collect();
        let inputs = Inputs::default();
        for style in ALL {
            let mut p = style_of(style);
            p.density = 1.0;
            let mut scratch = Scratch::default();
            let mut out = Vec::new();
            let frames = 2000;
            let start = std::time::Instant::now();
            for f in 0..frames {
                let t = f as f32 / 30.0;
                let pass = Pass { leds: &leds, covered: &covered, t, dt: 1.0 / 30.0, inputs: &inputs };
                out.clear();
                draw(style, &p, &mut scratch, &pass, &mut out);
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0 / frames as f64;
            println!("{style:?}: {ms:.4} ms per frame, {} particles", scratch.get::<Swarm>().bits.len());
        }
    }
}
