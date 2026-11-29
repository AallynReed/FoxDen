//! Flat op list and the stack machine that runs it.

use crate::PressIn;

/// Fixed environment slots shared by every program.
pub(crate) mod slot {
    pub const T: u16 = 0;
    pub const DT: u16 = 1;
    pub const LEVEL: u16 = 2;
    pub const BEAT: u16 = 3;
    pub const BATTERY: u16 = 4;
    pub const CHARGING: u16 = 5;
    pub const HOUR: u16 = 6;
    pub const PRESSES: u16 = 7;
    pub const X: u16 = 8;
    pub const Y: u16 = 9;
    pub const INDEX: u16 = 10;
    pub const DEVICE: u16 = 11;
    pub const KIND: u16 = 12;
    pub const KEY: u16 = 13;
    pub const PRESS: u16 = 14;
    pub const PRESS_AGE: u16 = 15;
    pub const COVER: u16 = 16;
    pub const BAND0: u16 = 17;
    pub const FIXED: u16 = BAND0 + 16;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum F1 {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Abs,
    Floor,
    Ceil,
    Round,
    Fract,
    Sqrt,
    Exp,
    Log,
    Sign,
    Tri,
    IsNan,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum F2 {
    Pow,
    Atan2,
    Hypot,
    Step,
    Fallback,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum F3 {
    Clamp,
    Mix,
    Smoothstep,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Op {
    Num(f32),
    Col(f32, f32, f32),
    Load(u16),
    LoadC(u16),
    Neg,
    NegC,
    Not,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    AddC,
    SubC,
    MulC,
    MulCN,
    MulNC,
    DivCN,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
    Jz(u32),
    Jmp(u32),
    F1(F1),
    F2(F2),
    F3(F3),
    Min(u8),
    Max(u8),
    MixC,
    Hsv,
    Rgb,
    Rgb255,
    Grey,
    R,
    G,
    B,
    Luma,
    Palette(u8),
    Gradient(u8),
    Noise(u8),
    Fbm(u8),
    Hash(u8),
    Rand(u16),
    Band,
    Audio,
    Ripple,
}

impl Op {
    /// Worst-case cost in budget units; `Ripple` also costs `RIPPLE_PER_PRESS` per press.
    pub(crate) fn cost(self) -> u64 {
        match self {
            Op::Noise(n) => 8 * n as u64,
            Op::Fbm(n) => 32 * n as u64,
            Op::Palette(n) | Op::Gradient(n) => 2 + n as u64,
            Op::Min(n) | Op::Max(n) | Op::Hash(n) => n as u64,
            Op::Hsv | Op::Ripple => 4,
            _ => 1,
        }
    }
}

pub(crate) const RIPPLE_PER_PRESS: u64 = 4;

pub(crate) struct Ctx<'a> {
    pub seed: u32,
    pub presses: &'a [PressIn],
}

#[inline]
fn pop(st: &mut Vec<f32>) -> f32 {
    st.pop().unwrap_or(0.0)
}

#[inline]
pub(crate) fn pop3(st: &mut Vec<f32>) -> [f32; 3] {
    let b = pop(st);
    let g = pop(st);
    let r = pop(st);
    [r, g, b]
}

#[inline]
fn push3(st: &mut Vec<f32>, c: [f32; 3]) {
    st.extend_from_slice(&c);
}

#[inline]
fn get(env: &[f32], s: u16) -> f32 {
    env.get(s as usize).copied().unwrap_or(0.0)
}

#[inline]
pub(crate) fn truthy(v: f32) -> bool {
    v != 0.0 && !v.is_nan()
}

#[inline]
fn b2f(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

#[inline]
fn bin(st: &mut Vec<f32>, f: impl Fn(f32, f32) -> f32) {
    let b = pop(st);
    let a = pop(st);
    st.push(f(a, b));
}

#[inline]
fn binc(st: &mut Vec<f32>, f: impl Fn(f32, f32) -> f32) {
    let b = pop3(st);
    let a = pop3(st);
    push3(st, [f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2])]);
}

#[inline]
fn un(st: &mut Vec<f32>, f: impl Fn(f32) -> f32) {
    let a = pop(st);
    st.push(f(a));
}

#[inline]
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}

#[inline]
fn fract(x: f32) -> f32 {
    x - x.floor()
}

pub(crate) fn hsv(h: f32, s: f32, v: f32) -> [f32; 3] {
    let s = s.clamp(0.0, 1.0);
    let h = fract(h) * 6.0;
    let i = h.floor();
    let f = h - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let u = v * (1.0 - s * (1.0 - f));
    match i as i32 {
        0 => [v, u, p],
        1 => [q, v, p],
        2 => [p, v, u],
        3 => [p, q, v],
        4 => [u, p, v],
        _ => [v, p, q],
    }
}

#[inline]
pub(crate) fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[inline]
pub(crate) fn mix_hash(a: u32, b: u32) -> u32 {
    hash32(a ^ hash32(b).wrapping_add(0x9e37_79b9))
}

#[inline]
pub(crate) fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

fn lattice(x: i32, y: i32, z: i32) -> f32 {
    unit(mix_hash(mix_hash(x as u32, y as u32), z as u32))
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

pub(crate) fn noise3(x: f32, y: f32, z: f32) -> f32 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let (u, v, w) = (fade(x - fx), fade(y - fy), fade(z - fz));
    let c = |dx: i32, dy: i32, dz: i32| {
        lattice(ix.wrapping_add(dx), iy.wrapping_add(dy), iz.wrapping_add(dz))
    };
    let x00 = mix(c(0, 0, 0), c(1, 0, 0), u);
    let x10 = mix(c(0, 1, 0), c(1, 1, 0), u);
    let x01 = mix(c(0, 0, 1), c(1, 0, 1), u);
    let x11 = mix(c(0, 1, 1), c(1, 1, 1), u);
    mix(mix(x00, x10, v), mix(x01, x11, v), w)
}

fn fbm3(x: f32, y: f32, z: f32) -> f32 {
    let (mut sum, mut amp, mut f) = (0.0, 0.5, 1.0);
    for _ in 0..4 {
        sum += amp * noise3(x * f, y * f, z * f);
        amp *= 0.5;
        f *= 2.0;
    }
    sum / 0.9375
}

fn args3(st: &mut Vec<f32>, n: u8) -> [f32; 3] {
    let mut a = [0.0; 3];
    for k in (0..n as usize).rev() {
        let v = pop(st);
        if let Some(s) = a.get_mut(k) {
            *s = v;
        }
    }
    a
}

fn colours(st: &mut Vec<f32>, n: u8) -> ([[f32; 3]; crate::MAX_ARGS], usize) {
    let n = (n as usize).clamp(1, crate::MAX_ARGS);
    let mut c = [[0.0; 3]; crate::MAX_ARGS];
    for k in (0..n).rev() {
        c[k] = pop3(st);
    }
    (c, n)
}

/// Runs `code`, leaving its result on `st`.
pub(crate) fn exec(code: &[Op], env: &[f32], st: &mut Vec<f32>, ctx: &Ctx) {
    st.clear();
    let mut ip = 0usize;
    while let Some(&op) = code.get(ip) {
        ip += 1;
        match op {
            Op::Num(v) => st.push(v),
            Op::Col(r, g, b) => push3(st, [r, g, b]),
            Op::Load(s) => st.push(get(env, s)),
            Op::LoadC(s) => push3(st, [get(env, s), get(env, s + 1), get(env, s + 2)]),
            Op::Neg => un(st, |a| -a),
            Op::NegC => {
                let c = pop3(st);
                push3(st, [-c[0], -c[1], -c[2]]);
            }
            Op::Not => un(st, |a| b2f(!truthy(a))),
            Op::Add => bin(st, |a, b| a + b),
            Op::Sub => bin(st, |a, b| a - b),
            Op::Mul => bin(st, |a, b| a * b),
            Op::Div => bin(st, |a, b| a / b),
            Op::Mod => bin(st, |a, b| a - b * (a / b).floor()),
            Op::AddC => binc(st, |a, b| a + b),
            Op::SubC => binc(st, |a, b| a - b),
            Op::MulC => binc(st, |a, b| a * b),
            Op::MulCN | Op::DivCN => {
                let n = pop(st);
                let n = if op == Op::DivCN { 1.0 / n } else { n };
                let c = pop3(st);
                push3(st, [c[0] * n, c[1] * n, c[2] * n]);
            }
            Op::MulNC => {
                let c = pop3(st);
                let n = pop(st);
                push3(st, [c[0] * n, c[1] * n, c[2] * n]);
            }
            Op::Lt => bin(st, |a, b| b2f(a < b)),
            Op::Le => bin(st, |a, b| b2f(a <= b)),
            Op::Gt => bin(st, |a, b| b2f(a > b)),
            Op::Ge => bin(st, |a, b| b2f(a >= b)),
            Op::Eq => bin(st, |a, b| b2f(a == b)),
            Op::Ne => bin(st, |a, b| b2f(a != b)),
            Op::And => bin(st, |a, b| b2f(truthy(a) && truthy(b))),
            Op::Or => bin(st, |a, b| b2f(truthy(a) || truthy(b))),
            Op::Jz(to) => {
                if !truthy(pop(st)) {
                    ip = to as usize;
                }
            }
            Op::Jmp(to) => ip = to as usize,
            Op::F1(f) => un(st, |a| match f {
                F1::Sin => a.sin(),
                F1::Cos => a.cos(),
                F1::Tan => a.tan(),
                F1::Asin => a.asin(),
                F1::Acos => a.acos(),
                F1::Atan => a.atan(),
                F1::Abs => a.abs(),
                F1::Floor => a.floor(),
                F1::Ceil => a.ceil(),
                F1::Round => a.round(),
                F1::Fract => fract(a),
                F1::Sqrt => a.sqrt(),
                F1::Exp => a.exp(),
                F1::Log => a.ln(),
                F1::Sign => {
                    if a > 0.0 {
                        1.0
                    } else if a < 0.0 {
                        -1.0
                    } else {
                        0.0
                    }
                }
                F1::Tri => 1.0 - (2.0 * fract(a) - 1.0).abs(),
                F1::IsNan => b2f(!a.is_finite()),
            }),
            Op::F2(f) => bin(st, |a, b| match f {
                F2::Pow => a.powf(b),
                F2::Atan2 => a.atan2(b),
                F2::Hypot => a.hypot(b),
                F2::Step => b2f(b >= a),
                F2::Fallback => {
                    if a.is_finite() {
                        a
                    } else {
                        b
                    }
                }
            }),
            Op::F3(f) => {
                let c = pop(st);
                let b = pop(st);
                let a = pop(st);
                st.push(match f {
                    F3::Clamp => a.max(b).min(c),
                    F3::Mix => mix(a, b, c),
                    F3::Smoothstep => {
                        let t = ((c - a) / (b - a)).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    }
                });
            }
            Op::Min(n) | Op::Max(n) => {
                let mut v = pop(st);
                for _ in 1..n {
                    let w = pop(st);
                    v = if matches!(op, Op::Min(_)) { v.min(w) } else { v.max(w) };
                }
                st.push(v);
            }
            Op::MixC => {
                let t = pop(st);
                let b = pop3(st);
                let a = pop3(st);
                push3(st, mix3(a, b, t));
            }
            Op::Hsv => {
                let [h, s, v] = pop3(st);
                push3(st, hsv(h, s, v));
            }
            Op::Rgb => {}
            Op::Rgb255 => {
                let c = pop3(st);
                push3(st, [c[0] / 255.0, c[1] / 255.0, c[2] / 255.0]);
            }
            Op::Grey => {
                let v = pop(st);
                push3(st, [v, v, v]);
            }
            Op::R | Op::G | Op::B | Op::Luma => {
                let c = pop3(st);
                st.push(match op {
                    Op::R => c[0],
                    Op::G => c[1],
                    Op::B => c[2],
                    _ => 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2],
                });
            }
            Op::Palette(n) => {
                let (c, n) = colours(st, n);
                let t = pop(st);
                let s = fract(t) * n as f32;
                let i = (s.floor() as usize).min(n - 1);
                push3(st, mix3(c[i], c[(i + 1) % n], s - i as f32));
            }
            Op::Gradient(n) => {
                let (c, n) = colours(st, n);
                let t = pop(st);
                if n == 1 {
                    push3(st, c[0]);
                } else {
                    let s = t.clamp(0.0, 1.0) * (n - 1) as f32;
                    let i = (s.floor() as usize).min(n - 2);
                    push3(st, mix3(c[i], c[i + 1], s - i as f32));
                }
            }
            Op::Noise(n) => {
                let [x, y, z] = args3(st, n);
                st.push(noise3(x, y, z));
            }
            Op::Fbm(n) => {
                let [x, y, z] = args3(st, n);
                st.push(fbm3(x, y, z));
            }
            Op::Hash(n) => {
                let [x, y, z] = args3(st, n);
                let h = mix_hash(mix_hash(x.to_bits(), y.to_bits()), z.to_bits());
                st.push(unit(h));
            }
            Op::Rand(site) => st.push(unit(mix_hash(ctx.seed, site as u32))),
            Op::Band => {
                let i = pop(st);
                let i = if i.is_finite() { i.floor().clamp(0.0, 15.0) as u16 } else { 0 };
                st.push(get(env, slot::BAND0 + i));
            }
            Op::Audio => {
                let x = pop(st);
                let p = if x.is_finite() { x.clamp(0.0, 1.0) * 15.0 } else { 0.0 };
                let i = (p.floor() as u16).min(14);
                let f = p - i as f32;
                st.push(mix(get(env, slot::BAND0 + i), get(env, slot::BAND0 + i + 1), f));
            }
            Op::Ripple => {
                let fade = pop(st).max(1e-4);
                let width = pop(st).max(1e-4);
                let speed = pop(st);
                let (lx, ly) = (get(env, slot::X), get(env, slot::Y));
                let mut v: f32 = 0.0;
                for p in ctx.presses {
                    let d = (lx - p.x).hypot(ly - p.y);
                    let ring = (1.0 - (d - p.age * speed).abs() / width).max(0.0);
                    v = v.max(ring * (1.0 - p.age / fade).max(0.0));
                }
                st.push(v);
            }
        }
    }
}
