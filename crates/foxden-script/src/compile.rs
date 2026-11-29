//! Turns an effect's JSON into checked, flat op lists.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use crate::parse::{self, BOp, Expr, Node, PResult, UOp, hex_color};
use crate::vm::{F1, F2, F3, Op, slot};
use crate::{Diag, ParamDef, ParamKind, Uses};
use crate::{
    MAX_ARGS, MAX_FIELDS, MAX_LETS, MAX_OPTIONS, MAX_PARAMS, MAX_PARTICLES, MAX_SOURCE_BYTES,
    MAX_STATE, MAX_VARS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ty {
    Num,
    Col,
}

impl Ty {
    fn name(self) -> &'static str {
        match self {
            Ty::Num => "a number",
            Ty::Col => "a colour",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Code {
    pub ops: Vec<Op>,
    pub ty: Ty,
    pub cost: u64,
    pub ripples: u64,
}

impl Code {
    fn new(ops: Vec<Op>, ty: Ty) -> Code {
        let cost = ops.iter().map(|o| o.cost()).sum();
        let ripples = ops.iter().filter(|o| matches!(o, Op::Ripple)).count() as u64;
        Code { ops, ty, cost, ripples }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Assign {
    pub slot: u16,
    pub code: Code,
}

#[derive(Debug, Clone)]
pub(crate) struct StateDef {
    pub slot: u16,
    pub init: Code,
    pub next: Code,
}

/// Particle field indices; custom fields follow `SEED`.
pub(crate) mod field {
    pub const X: usize = 0;
    pub const Y: usize = 1;
    pub const LIFE: usize = 4;
    pub const SIZE: usize = 5;
    pub const AGE: usize = 6;
    pub const SEED: usize = 7;
}

const BUILTIN_FIELDS: [(&str, f32); 8] = [
    ("x", 0.5),
    ("y", 0.5),
    ("vx", 0.0),
    ("vy", 0.0),
    ("life", 2.0),
    ("size", 0.03),
    ("age", 0.0),
    ("seed", 0.0),
];

#[derive(Debug, Clone)]
pub(crate) struct Emitter {
    pub max: usize,
    pub rate: Code,
    pub base: u16,
    pub defaults: Vec<f32>,
    pub spawn: Vec<Assign>,
    pub update: Vec<Assign>,
    pub alive: Option<Code>,
    pub color: Code,
    pub alpha: Code,
    pub size: Code,
}

#[derive(Debug, Clone)]
pub(crate) struct Inner {
    pub name: String,
    pub label: String,
    pub description: String,
    pub params: Vec<ParamDef>,
    pub param_slots: Vec<u16>,
    pub uses: Uses,
    pub sensors: Vec<(String, u16)>,
    pub env_size: usize,
    pub lets: Vec<Assign>,
    pub state: Vec<StateDef>,
    pub state_base: u16,
    pub state_width: usize,
    pub vars: Vec<Assign>,
    pub color: Code,
    pub alpha: Code,
    pub emitter: Option<Emitter>,
    pub need_press: bool,
}

#[derive(Debug, Clone, Copy)]
enum Sym {
    Slot(u16, Ty),
    Const(f32),
    Choice(u16, usize),
    No(&'static str),
}

type Scope = HashMap<String, Sym>;

const FRAME_INPUTS: [(&str, u16); 8] = [
    ("t", slot::T),
    ("dt", slot::DT),
    ("level", slot::LEVEL),
    ("beat", slot::BEAT),
    ("battery", slot::BATTERY),
    ("charging", slot::CHARGING),
    ("hour", slot::HOUR),
    ("presses", slot::PRESSES),
];

const LED_INPUTS: [(&str, u16); 9] = [
    ("x", slot::X),
    ("y", slot::Y),
    ("index", slot::INDEX),
    ("device", slot::DEVICE),
    ("kind", slot::KIND),
    ("key", slot::KEY),
    ("press", slot::PRESS),
    ("press_age", slot::PRESS_AGE),
    ("cover", slot::COVER),
];

const CONSTS: [(&str, f32); 11] = [
    ("pi", std::f32::consts::PI),
    ("tau", std::f32::consts::TAU),
    ("true", 1.0),
    ("false", 0.0),
    ("motherboard", 0.0),
    ("memory", 1.0),
    ("gpu", 2.0),
    ("keyboard", 3.0),
    ("mouse", 4.0),
    ("strip", 5.0),
    ("other", 6.0),
];

pub(crate) const FUNCTIONS: &[&str] = &[
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "abs", "floor", "ceil", "round",
    "fract", "sqrt", "exp", "log", "pow", "sign", "tri", "isnan", "fallback", "hypot", "step",
    "min", "max", "clamp", "mix", "lerp", "smoothstep", "mod", "if", "noise", "fbm", "hash",
    "rand", "hsv", "rgb", "rgb255", "hex", "grey", "gray", "r", "g", "b", "luma", "palette",
    "gradient", "band", "audio", "temp", "key", "device", "ripple",
];

const TOP_KEYS: &[&str] = &[
    "name", "label", "description", "params", "let", "vars", "state", "color", "alpha",
    "emitter",
];

const STR_ERR: &str = "text in quotes is only allowed inside key(), device(), temp() and hex(), or when comparing a choice parameter with ==";

fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    matches!(c.next(), Some('a'..='z' | '_'))
        && c.all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'))
        && s.len() <= 32
}

fn reserved(s: &str) -> bool {
    FRAME_INPUTS.iter().any(|f| f.0 == s)
        || LED_INPUTS.iter().any(|f| f.0 == s)
        || CONSTS.iter().any(|f| f.0 == s)
        || BUILTIN_FIELDS.iter().any(|f| f.0 == s)
}

/// Approximate serialized size, walked without recursion and stopped past `cap`.
fn json_size(v: &Value, cap: usize) -> usize {
    let mut stack = vec![v];
    let mut n = 0usize;
    while let Some(v) = stack.pop() {
        n += match v {
            Value::Null | Value::Bool(_) => 5,
            Value::Number(x) => x.to_string().len(),
            Value::String(s) => s.len() + 2,
            Value::Array(a) => {
                stack.extend(a.iter());
                2 + a.len()
            }
            Value::Object(o) => {
                for (k, v) in o {
                    n += k.len() + 4;
                    stack.push(v);
                }
                2
            }
        };
        if n > cap {
            break;
        }
    }
    n
}

pub(crate) fn parse_color(v: &Value) -> Option<[f32; 3]> {
    match v {
        Value::String(s) => hex_color(s.trim()),
        Value::Array(a) if a.len() == 3 => {
            let mut c = [0.0; 3];
            for (k, x) in a.iter().enumerate() {
                let x = x.as_f64()? as f32;
                if !x.is_finite() {
                    return None;
                }
                c[k] = x.clamp(0.0, 255.0) / 255.0;
            }
            Some(c)
        }
        _ => None,
    }
}

pub(crate) fn hex_string(c: [f32; 3]) -> String {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]))
}

pub(crate) enum PVal {
    Num(f32),
    Col([f32; 3]),
}

/// A parameter's value from user input, falling back to the default.
pub(crate) fn param_value(def: &ParamDef, v: Option<&Value>) -> PVal {
    match &def.kind {
        ParamKind::Range { min, max, .. } => {
            let d = def.default.as_f64().unwrap_or(*min as f64) as f32;
            let x = v.and_then(Value::as_f64).map(|x| x as f32).filter(|x| !x.is_nan());
            PVal::Num(x.unwrap_or(d).clamp(*min, *max))
        }
        ParamKind::Color => {
            let d = parse_color(&def.default).unwrap_or([1.0; 3]);
            PVal::Col(v.and_then(parse_color).unwrap_or(d))
        }
        ParamKind::Choice { options } => {
            let find = |s: &str| options.iter().position(|o| o == s);
            let d = def.default.as_str().and_then(find).unwrap_or(0);
            let i = match v {
                Some(Value::String(s)) => find(s),
                Some(Value::Number(n)) => n
                    .as_f64()
                    .filter(|x| x.is_finite())
                    .map(|x| (x.round().max(0.0) as usize).min(options.len().saturating_sub(1))),
                _ => None,
            };
            PVal::Num(i.unwrap_or(d) as f32)
        }
        ParamKind::Toggle => {
            let d = def.default.as_bool().unwrap_or(false);
            let b = match v {
                Some(Value::Bool(b)) => *b,
                Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
                _ => d,
            };
            PVal::Num(if b { 1.0 } else { 0.0 })
        }
    }
}

struct C<'a> {
    diags: Vec<Diag>,
    keys: &'a dyn Fn(&str) -> Option<u32>,
    next: u16,
    sensors: Vec<(String, u16)>,
    uses: Uses,
    need_press: bool,
    params: Vec<ParamDef>,
    rand_sites: u16,
    taken: HashSet<String>,
}

impl C<'_> {
    fn err(&mut self, path: impl Into<String>, pos: Option<usize>, msg: impl Into<String>) {
        self.diags.push(Diag { path: path.into(), pos, message: msg.into() });
    }

    fn alloc(&mut self, ty: Ty) -> u16 {
        let s = self.next;
        self.next = self.next.saturating_add(if ty == Ty::Col { 3 } else { 1 });
        s
    }

    fn claim(&mut self, path: &str, name: &str) -> bool {
        if !is_ident(name) {
            self.err(path, None, format!("`{name}` is not a valid name: use a-z, 0-9 and _, starting with a letter, at most 32 characters"));
            false
        } else if reserved(name) {
            self.err(path, None, format!("`{name}` is a built-in name; pick another"));
            false
        } else if !self.taken.insert(name.to_string()) {
            self.err(path, None, format!("`{name}` is already defined"));
            false
        } else {
            true
        }
    }

    fn parse(&mut self, path: &str, v: &Value) -> Option<Expr> {
        let text = match v {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => (if *b { "1" } else { "0" }).to_string(),
            _ => {
                self.err(path, None, "expected an expression in a string");
                return None;
            }
        };
        match parse::parse(&text) {
            Ok(e) => Some(e),
            Err((pos, msg)) => {
                self.err(path, Some(pos), msg);
                None
            }
        }
    }

    fn compile(&mut self, path: &str, e: &Expr, sc: &Scope, want: Option<Ty>) -> Option<Code> {
        let mut ops = Vec::new();
        match self.emit(e, sc, &mut ops) {
            Ok(ty) => {
                if let Some(w) = want.filter(|w| *w != ty) {
                    self.err(path, Some(e.pos), format!("expected {}, found {}", w.name(), ty.name()));
                    return None;
                }
                Some(Code::new(ops, ty))
            }
            Err((pos, msg)) => {
                self.err(path, Some(pos), msg);
                None
            }
        }
    }

    fn emit(&mut self, e: &Expr, sc: &Scope, o: &mut Vec<Op>) -> PResult<Ty> {
        match &e.node {
            Node::Num(v) => {
                o.push(Op::Num(*v));
                Ok(Ty::Num)
            }
            Node::Col(c) => {
                o.push(Op::Col(c[0], c[1], c[2]));
                Ok(Ty::Col)
            }
            Node::Str(_) => Err((e.pos, STR_ERR.into())),
            Node::Ident(n) => self.ident(n, e.pos, sc, o),
            Node::Unary(op, a) => {
                let t = self.emit(a, sc, o)?;
                match (op, t) {
                    (UOp::Neg, Ty::Num) => o.push(Op::Neg),
                    (UOp::Neg, Ty::Col) => o.push(Op::NegC),
                    (UOp::Not, Ty::Num) => o.push(Op::Not),
                    (UOp::Not, Ty::Col) => return Err((e.pos, "`!` needs a number, found a colour".into())),
                }
                Ok(t)
            }
            Node::Binary(op, a, b) => self.binary(*op, a, b, e.pos, sc, o),
            Node::Cond(c, a, b) => self.cond(c, a, b, sc, o),
            Node::Call(name, args) => self.call(name, args, e.pos, sc, o),
        }
    }

    fn ident(&mut self, n: &str, pos: usize, sc: &Scope, o: &mut Vec<Op>) -> PResult<Ty> {
        match sc.get(n) {
            Some(Sym::Slot(s, t)) => {
                o.push(if *t == Ty::Num { Op::Load(*s) } else { Op::LoadC(*s) });
                match n {
                    "level" | "beat" => self.uses.audio = true,
                    "press" | "press_age" => {
                        self.uses.keys = true;
                        self.need_press = true;
                    }
                    "presses" => self.uses.keys = true,
                    "battery" | "charging" => self.uses.battery = true,
                    "hour" => self.uses.clock = true,
                    _ => {}
                }
                Ok(*t)
            }
            Some(Sym::Choice(s, _)) => {
                o.push(Op::Load(*s));
                Ok(Ty::Num)
            }
            Some(Sym::Const(v)) => {
                o.push(Op::Num(*v));
                Ok(Ty::Num)
            }
            Some(Sym::No(why)) => Err((pos, format!("`{n}` {why}"))),
            None if FUNCTIONS.contains(&n) => Err((pos, format!("`{n}` is a function; call it like {n}(...)"))),
            None => Err((pos, format!("unknown name `{n}`"))),
        }
    }

    fn choice_cmp(&self, a: &Expr, b: &Expr, sc: &Scope) -> Option<PResult<(u16, f32)>> {
        let (n, s, spos) = match (&a.node, &b.node) {
            (Node::Ident(n), Node::Str(s)) => (n, s, b.pos),
            (Node::Str(s), Node::Ident(n)) => (n, s, a.pos),
            _ => return None,
        };
        let Some(Sym::Choice(slot, pi)) = sc.get(n.as_str()) else { return None };
        let ParamKind::Choice { options } = &self.params[*pi].kind else { return None };
        Some(match options.iter().position(|o| o == s) {
            Some(i) => Ok((*slot, i as f32)),
            None => Err((spos, format!("`{n}` has no option '{s}'; options: {}", options.join(", ")))),
        })
    }

    fn binary(&mut self, op: BOp, a: &Expr, b: &Expr, pos: usize, sc: &Scope, o: &mut Vec<Op>) -> PResult<Ty> {
        if matches!(op, BOp::Eq | BOp::Ne)
            && let Some(r) = self.choice_cmp(a, b, sc)
        {
            let (slot, idx) = r?;
            o.extend([Op::Load(slot), Op::Num(idx), if op == BOp::Eq { Op::Eq } else { Op::Ne }]);
            return Ok(Ty::Num);
        }
        let ta = self.emit(a, sc, o)?;
        let tb = self.emit(b, sc, o)?;
        use Ty::{Col as C, Num as N};
        let (code, ty) = match (op, ta, tb) {
            (BOp::Add, N, N) => (Op::Add, N),
            (BOp::Sub, N, N) => (Op::Sub, N),
            (BOp::Mul, N, N) => (Op::Mul, N),
            (BOp::Div, N, N) => (Op::Div, N),
            (BOp::Mod, N, N) => (Op::Mod, N),
            (BOp::Add, C, C) => (Op::AddC, C),
            (BOp::Sub, C, C) => (Op::SubC, C),
            (BOp::Mul, C, C) => (Op::MulC, C),
            (BOp::Mul, C, N) => (Op::MulCN, C),
            (BOp::Mul, N, C) => (Op::MulNC, C),
            (BOp::Div, C, N) => (Op::DivCN, C),
            (BOp::Lt, N, N) => (Op::Lt, N),
            (BOp::Le, N, N) => (Op::Le, N),
            (BOp::Gt, N, N) => (Op::Gt, N),
            (BOp::Ge, N, N) => (Op::Ge, N),
            (BOp::Eq, N, N) => (Op::Eq, N),
            (BOp::Ne, N, N) => (Op::Ne, N),
            (BOp::And, N, N) => (Op::And, N),
            (BOp::Or, N, N) => (Op::Or, N),
            _ => {
                return Err((pos, format!("`{}` can't combine {} and {}", op.symbol(), ta.name(), tb.name())));
            }
        };
        o.push(code);
        Ok(ty)
    }

    fn cond(&mut self, c: &Expr, a: &Expr, b: &Expr, sc: &Scope, o: &mut Vec<Op>) -> PResult<Ty> {
        self.num(c, sc, o, "the condition")?;
        let jz = o.len();
        o.push(Op::Jz(0));
        let ta = self.emit(a, sc, o)?;
        let jmp = o.len();
        o.push(Op::Jmp(0));
        o[jz] = Op::Jz(o.len() as u32);
        let tb = self.emit(b, sc, o)?;
        o[jmp] = Op::Jmp(o.len() as u32);
        if ta != tb {
            return Err((b.pos, format!("both branches must have the same type: {} and {}", ta.name(), tb.name())));
        }
        Ok(ta)
    }

    fn num(&mut self, e: &Expr, sc: &Scope, o: &mut Vec<Op>, what: &str) -> PResult<()> {
        match self.emit(e, sc, o)? {
            Ty::Num => Ok(()),
            Ty::Col => Err((e.pos, format!("{what} must be a number, found a colour"))),
        }
    }

    fn col(&mut self, e: &Expr, sc: &Scope, o: &mut Vec<Op>, what: &str) -> PResult<()> {
        match self.emit(e, sc, o)? {
            Ty::Col => Ok(()),
            Ty::Num => Err((e.pos, format!("{what} must be a colour, found a number"))),
        }
    }

    fn nums(&mut self, name: &str, args: &[Expr], sc: &Scope, o: &mut Vec<Op>) -> PResult<()> {
        for (i, a) in args.iter().enumerate() {
            self.num(a, sc, o, &format!("argument {} of {name}()", i + 1))?;
        }
        Ok(())
    }

    fn text<'e>(&self, name: &str, args: &'e [Expr], pos: usize) -> PResult<(&'e str, usize)> {
        match args {
            [Expr { node: Node::Str(s), pos }] => Ok((s.as_str(), *pos)),
            _ => Err((pos, format!("{name}() takes one text argument, like {name}('...')"))),
        }
    }

    fn call(&mut self, name: &str, args: &[Expr], pos: usize, sc: &Scope, o: &mut Vec<Op>) -> PResult<Ty> {
        let n = args.len();
        let arity = |lo: usize, hi: usize| -> PResult<()> {
            if n < lo || n > hi {
                let want = if lo == hi { format!("{lo}") } else { format!("{lo} to {hi}") };
                Err((pos, format!("{name}() takes {want} arguments, got {n}")))
            } else {
                Ok(())
            }
        };
        let f1 = match name {
            "sin" => Some(F1::Sin),
            "cos" => Some(F1::Cos),
            "tan" => Some(F1::Tan),
            "asin" => Some(F1::Asin),
            "acos" => Some(F1::Acos),
            "atan" => Some(F1::Atan),
            "abs" => Some(F1::Abs),
            "floor" => Some(F1::Floor),
            "ceil" => Some(F1::Ceil),
            "round" => Some(F1::Round),
            "fract" => Some(F1::Fract),
            "sqrt" => Some(F1::Sqrt),
            "exp" => Some(F1::Exp),
            "log" => Some(F1::Log),
            "sign" => Some(F1::Sign),
            "tri" => Some(F1::Tri),
            "isnan" => Some(F1::IsNan),
            _ => None,
        };
        if let Some(f) = f1 {
            arity(1, 1)?;
            self.nums(name, args, sc, o)?;
            o.push(Op::F1(f));
            return Ok(Ty::Num);
        }
        let f2 = match name {
            "pow" => Some(Op::F2(F2::Pow)),
            "atan2" => Some(Op::F2(F2::Atan2)),
            "hypot" => Some(Op::F2(F2::Hypot)),
            "step" => Some(Op::F2(F2::Step)),
            "fallback" => Some(Op::F2(F2::Fallback)),
            "mod" => Some(Op::Mod),
            _ => None,
        };
        if let Some(op) = f2 {
            arity(2, 2)?;
            self.nums(name, args, sc, o)?;
            o.push(op);
            return Ok(Ty::Num);
        }
        match name {
            "clamp" | "smoothstep" => {
                arity(3, 3)?;
                self.nums(name, args, sc, o)?;
                o.push(Op::F3(if name == "clamp" { F3::Clamp } else { F3::Smoothstep }));
                Ok(Ty::Num)
            }
            "mix" | "lerp" => {
                arity(3, 3)?;
                let ta = self.emit(&args[0], sc, o)?;
                let tb = self.emit(&args[1], sc, o)?;
                if ta != tb {
                    return Err((args[1].pos, format!("{name}() needs two numbers or two colours, found {} and {}", ta.name(), tb.name())));
                }
                self.num(&args[2], sc, o, &format!("argument 3 of {name}()"))?;
                o.push(if ta == Ty::Num { Op::F3(F3::Mix) } else { Op::MixC });
                Ok(ta)
            }
            "min" | "max" => {
                arity(2, MAX_ARGS)?;
                self.nums(name, args, sc, o)?;
                o.push(if name == "min" { Op::Min(n as u8) } else { Op::Max(n as u8) });
                Ok(Ty::Num)
            }
            "if" => {
                arity(3, 3)?;
                self.cond(&args[0], &args[1], &args[2], sc, o)
            }
            "noise" | "fbm" | "hash" => {
                arity(1, 3)?;
                self.nums(name, args, sc, o)?;
                o.push(match name {
                    "noise" => Op::Noise(n as u8),
                    "fbm" => Op::Fbm(n as u8),
                    _ => Op::Hash(n as u8),
                });
                Ok(Ty::Num)
            }
            "rand" => {
                arity(0, 0)?;
                self.rand_sites = self.rand_sites.wrapping_add(1);
                o.push(Op::Rand(self.rand_sites));
                Ok(Ty::Num)
            }
            "hsv" | "rgb" | "rgb255" => {
                arity(3, 3)?;
                self.nums(name, args, sc, o)?;
                o.push(match name {
                    "hsv" => Op::Hsv,
                    "rgb" => Op::Rgb,
                    _ => Op::Rgb255,
                });
                Ok(Ty::Col)
            }
            "grey" | "gray" => {
                arity(1, 1)?;
                self.nums(name, args, sc, o)?;
                o.push(Op::Grey);
                Ok(Ty::Col)
            }
            "r" | "g" | "b" | "luma" => {
                arity(1, 1)?;
                self.col(&args[0], sc, o, &format!("the argument of {name}()"))?;
                o.push(match name {
                    "r" => Op::R,
                    "g" => Op::G,
                    "b" => Op::B,
                    _ => Op::Luma,
                });
                Ok(Ty::Num)
            }
            "palette" | "gradient" => {
                arity(2, MAX_ARGS)?;
                self.num(&args[0], sc, o, &format!("argument 1 of {name}()"))?;
                for (i, a) in args[1..].iter().enumerate() {
                    self.col(a, sc, o, &format!("argument {} of {name}()", i + 2))?;
                }
                let k = (n - 1) as u8;
                o.push(if name == "palette" { Op::Palette(k) } else { Op::Gradient(k) });
                Ok(Ty::Col)
            }
            "band" | "audio" => {
                arity(1, 1)?;
                self.nums(name, args, sc, o)?;
                self.uses.audio = true;
                o.push(if name == "band" { Op::Band } else { Op::Audio });
                Ok(Ty::Num)
            }
            "ripple" => {
                arity(3, 3)?;
                if !matches!(sc.get("index"), Some(Sym::Slot(..))) {
                    return Err((pos, "ripple() is per LED; use it in vars, state, color or alpha".into()));
                }
                self.nums(name, args, sc, o)?;
                self.uses.keys = true;
                o.push(Op::Ripple);
                Ok(Ty::Num)
            }
            "hex" => {
                let (s, p) = self.text(name, args, pos)?;
                let c = hex_color(s).ok_or_else(|| (p, format!("'{s}' is not a #rrggbb colour")))?;
                o.push(Op::Col(c[0], c[1], c[2]));
                Ok(Ty::Col)
            }
            "key" => {
                let (s, p) = self.text(name, args, pos)?;
                let code = (self.keys)(s).ok_or_else(|| (p, format!("unknown key '{s}'")))?;
                o.push(Op::Num(code as f32));
                Ok(Ty::Num)
            }
            "device" => {
                let (s, _) = self.text(name, args, pos)?;
                o.push(Op::Num(crate::device_hash(s) as f32));
                Ok(Ty::Num)
            }
            "temp" => {
                let (s, p) = self.text(name, args, pos)?;
                if s.is_empty() || s.len() > 64 {
                    return Err((p, "sensor name must be 1 to 64 characters".into()));
                }
                let slot = match self.sensors.iter().find(|x| x.0 == s) {
                    Some(x) => x.1,
                    None => {
                        if self.sensors.len() >= 16 {
                            return Err((p, "at most 16 different sensors".into()));
                        }
                        let slot = self.alloc(Ty::Num);
                        self.sensors.push((s.to_string(), slot));
                        slot
                    }
                };
                self.uses.temps = true;
                o.push(Op::Load(slot));
                Ok(Ty::Num)
            }
            _ => Err((pos, format!("unknown function `{name}`"))),
        }
    }

    /// Dependency order of named expressions; members of a cycle are reported and left out.
    fn order(&mut self, section: &str, items: &[(String, Expr)]) -> Vec<usize> {
        let names: HashMap<&str, usize> = items.iter().enumerate().map(|(i, x)| (x.0.as_str(), i)).collect();
        let deps: Vec<Vec<usize>> = items
            .iter()
            .map(|x| {
                let mut ids = Vec::new();
                x.1.idents(&mut ids);
                let mut d: Vec<usize> = ids.iter().filter_map(|n| names.get(n.as_str()).copied()).collect();
                d.sort_unstable();
                d.dedup();
                d
            })
            .collect();
        let mut mark = vec![0u8; items.len()];
        let mut out = Vec::new();
        let mut bad = Vec::new();
        fn visit(i: usize, deps: &[Vec<usize>], mark: &mut [u8], out: &mut Vec<usize>, bad: &mut Vec<usize>) -> bool {
            match mark[i] {
                2 => return true,
                1 => return false,
                _ => {}
            }
            mark[i] = 1;
            let mut ok = true;
            for &d in &deps[i] {
                ok &= visit(d, deps, mark, out, bad);
            }
            mark[i] = 2;
            if ok {
                out.push(i);
            } else {
                bad.push(i);
            }
            ok
        }
        for i in 0..items.len() {
            visit(i, &deps, &mut mark, &mut out, &mut bad);
        }
        for i in bad {
            self.err(format!("{section}.{}", items[i].0), None, format!("`{}` depends on itself", items[i].0));
        }
        out
    }

    fn param(&mut self, i: usize, v: &Value) -> Option<ParamDef> {
        let path = format!("params[{i}]");
        let Some(o) = v.as_object() else {
            self.err(path, None, "a parameter must be an object");
            return None;
        };
        for k in o.keys() {
            if !["name", "label", "type", "min", "max", "step", "default", "options"].contains(&k.as_str()) {
                self.err(format!("{path}.{k}"), None, format!("unknown field `{k}`"));
            }
        }
        let name = o.get("name").and_then(Value::as_str).unwrap_or("").to_string();
        if name == "name" || name == "kind" {
            self.err(format!("{path}.name"), None, format!("`{name}` is reserved for FoxDen's own use"));
            return None;
        }
        if !self.claim(&format!("{path}.name"), &name) {
            return None;
        }
        let label = match o.get("label") {
            Some(Value::String(s)) if !s.is_empty() && s.chars().count() <= 60 => s.clone(),
            None => name.clone(),
            _ => {
                self.err(format!("{path}.label"), None, "label must be text of 1 to 60 characters");
                name.clone()
            }
        };
        let num = |c: &mut Self, k: &str| -> Option<f32> {
            let v = o.get(k)?;
            match v.as_f64().map(|x| x as f32).filter(|x| x.is_finite()) {
                Some(x) => Some(x),
                None => {
                    c.err(format!("{path}.{k}"), None, format!("{k} must be a number"));
                    None
                }
            }
        };
        let ty = o.get("type").and_then(Value::as_str).unwrap_or("");
        let (kind, default) = match ty {
            "range" => {
                let (Some(min), Some(max)) = (num(self, "min"), num(self, "max")) else {
                    if !o.contains_key("min") || !o.contains_key("max") {
                        self.err(path, None, "a range needs min and max");
                    }
                    return None;
                };
                if min >= max {
                    self.err(format!("{path}.max"), None, "max must be greater than min");
                    return None;
                }
                let step = match num(self, "step") {
                    Some(s) if s > 0.0 => s,
                    Some(_) => {
                        self.err(format!("{path}.step"), None, "step must be greater than 0");
                        return None;
                    }
                    None => (max - min) / 100.0,
                };
                let d = num(self, "default").unwrap_or(min);
                if d < min || d > max {
                    self.err(format!("{path}.default"), None, format!("default must be between {min} and {max}"));
                }
                (ParamKind::Range { min, max, step }, Value::from(d.clamp(min, max) as f64))
            }
            "color" => {
                let d = match o.get("default") {
                    None => [1.0; 3],
                    Some(v) => match parse_color(v) {
                        Some(c) => c,
                        None => {
                            self.err(format!("{path}.default"), None, "default must be \"#rrggbb\"");
                            [1.0; 3]
                        }
                    },
                };
                (ParamKind::Color, Value::from(hex_string(d)))
            }
            "choice" => {
                let opts: Vec<String> = match o.get("options").and_then(Value::as_array) {
                    Some(a) if !a.is_empty() && a.len() <= MAX_OPTIONS => a
                        .iter()
                        .map(|x| x.as_str().unwrap_or("").to_string())
                        .collect(),
                    _ => {
                        self.err(format!("{path}.options"), None, format!("a choice needs 1 to {MAX_OPTIONS} options"));
                        return None;
                    }
                };
                if opts.iter().any(|s| s.is_empty() || s.chars().count() > 40) {
                    self.err(format!("{path}.options"), None, "options must be text of 1 to 40 characters");
                    return None;
                }
                if opts.iter().collect::<HashSet<_>>().len() != opts.len() {
                    self.err(format!("{path}.options"), None, "options must be different");
                    return None;
                }
                let d = match o.get("default") {
                    None => opts[0].clone(),
                    Some(Value::String(s)) if opts.contains(s) => s.clone(),
                    _ => {
                        self.err(format!("{path}.default"), None, "default must be one of the options");
                        opts[0].clone()
                    }
                };
                (ParamKind::Choice { options: opts }, Value::from(d))
            }
            "toggle" => {
                let d = match o.get("default") {
                    None => false,
                    Some(Value::Bool(b)) => *b,
                    _ => {
                        self.err(format!("{path}.default"), None, "default must be true or false");
                        false
                    }
                };
                (ParamKind::Toggle, Value::from(d))
            }
            _ => {
                self.err(format!("{path}.type"), None, "type must be \"range\", \"color\", \"choice\" or \"toggle\"");
                return None;
            }
        };
        Some(ParamDef { name, label, kind, default })
    }

    /// Named expressions from a JSON object, with their names claimed.
    fn named(&mut self, section: &str, v: Option<&Value>, max: usize) -> Vec<(String, Expr)> {
        let Some(v) = v else { return Vec::new() };
        let Some(o) = v.as_object() else {
            self.err(section, None, "must be an object of name: expression");
            return Vec::new();
        };
        if o.len() > max {
            self.err(section, None, format!("at most {max} entries"));
            return Vec::new();
        }
        let mut out = Vec::new();
        for (k, v) in o {
            let path = format!("{section}.{k}");
            if self.claim(&path, k)
                && let Some(e) = self.parse(&path, v)
            {
                out.push((k.clone(), e));
            }
        }
        out
    }

    fn emitter(&mut self, v: &Value, frame: &Scope) -> Option<Emitter> {
        let Some(o) = v.as_object() else {
            self.err("emitter", None, "emitter must be an object");
            return None;
        };
        for k in o.keys() {
            if !["max", "rate", "spawn", "update", "alive", "color", "alpha", "size"].contains(&k.as_str()) {
                self.err(format!("emitter.{k}"), None, format!("unknown field `{k}`"));
            }
        }
        let max = match o.get("max") {
            None => 100,
            Some(v) => match v.as_f64() {
                Some(m) if m >= 1.0 && m <= MAX_PARTICLES as f64 && m.fract() == 0.0 => m as usize,
                _ => {
                    self.err("emitter.max", None, format!("max must be a whole number from 1 to {MAX_PARTICLES}"));
                    return None;
                }
            },
        };
        let rate = match o.get("rate") {
            Some(v) => self.parse("emitter.rate", v).and_then(|e| self.compile("emitter.rate", &e, frame, Some(Ty::Num))),
            None => {
                self.err("emitter.rate", None, "an emitter needs a rate (particles per second)");
                None
            }
        };

        let spawn_obj = match o.get("spawn") {
            None => Map::new(),
            Some(Value::Object(m)) => m.clone(),
            Some(_) => {
                self.err("emitter.spawn", None, "spawn must be an object of field: expression");
                Map::new()
            }
        };
        let mut names: Vec<String> = BUILTIN_FIELDS.iter().map(|f| f.0.to_string()).collect();
        let mut defaults: Vec<f32> = BUILTIN_FIELDS.iter().map(|f| f.1).collect();
        let mut spawn_items = Vec::new();
        for (k, v) in &spawn_obj {
            let path = format!("emitter.spawn.{k}");
            if k == "age" || k == "seed" {
                self.err(path, None, format!("`{k}` is set by the engine"));
                continue;
            }
            if !names.contains(k) {
                if names.len() >= BUILTIN_FIELDS.len() + MAX_FIELDS {
                    self.err(path, None, format!("at most {MAX_FIELDS} custom particle fields"));
                    continue;
                }
                if !self.claim(&path, k) {
                    continue;
                }
                names.push(k.clone());
                defaults.push(0.0);
            }
            if let Some(e) = self.parse(&path, v) {
                spawn_items.push((k.clone(), e));
            }
        }
        let base = self.next;
        self.next = self.next.saturating_add(names.len() as u16);
        let mut ps = frame.clone();
        for (n, _) in LED_INPUTS {
            ps.insert(n.into(), Sym::No("is a per-LED input; particle expressions can't read it"));
        }
        for (i, n) in names.iter().enumerate() {
            ps.insert(n.clone(), Sym::Slot(base + i as u16, Ty::Num));
        }
        let slot_of = |n: &str| names.iter().position(|x| x == n).map(|i| base + i as u16);

        let mut spawn = Vec::new();
        for i in self.order("emitter.spawn", &spawn_items) {
            let (n, e) = &spawn_items[i];
            if let (Some(code), Some(slot)) = (self.compile(&format!("emitter.spawn.{n}"), e, &ps, Some(Ty::Num)), slot_of(n)) {
                spawn.push(Assign { slot, code });
            }
        }
        let mut update = Vec::new();
        match o.get("update") {
            None => {}
            Some(Value::Object(m)) => {
                for (k, v) in m {
                    let path = format!("emitter.update.{k}");
                    if k == "age" || k == "seed" {
                        self.err(path, None, format!("`{k}` is set by the engine"));
                        continue;
                    }
                    let Some(slot) = slot_of(k) else {
                        self.err(path, None, format!("`{k}` is not a particle field; give it a starting value in spawn"));
                        continue;
                    };
                    if let Some(code) = self.parse(&path, v).and_then(|e| self.compile(&path, &e, &ps, Some(Ty::Num))) {
                        update.push(Assign { slot, code });
                    }
                }
            }
            Some(_) => self.err("emitter.update", None, "update must be an object of field: expression"),
        }
        let draw = |c: &mut Self, k: &str, dflt: &str, ty: Ty| -> Option<Code> {
            let path = format!("emitter.{k}");
            let v = o.get(k).cloned().unwrap_or_else(|| Value::from(dflt));
            c.parse(&path, &v).and_then(|e| c.compile(&path, &e, &ps, Some(ty)))
        };
        let alive = if o.contains_key("alive") { Some(draw(self, "alive", "1", Ty::Num)?) } else { None };
        let color = draw(self, "color", "#ffffff", Ty::Col);
        let alpha = draw(self, "alpha", "1", Ty::Num);
        let size = draw(self, "size", "size", Ty::Num);
        Some(Emitter { max, rate: rate?, base, defaults, spawn, update, alive, color: color?, alpha: alpha?, size: size? })
    }
}

pub(crate) fn compile(src: &Value, keys: &dyn Fn(&str) -> Option<u32>) -> Result<Inner, Vec<Diag>> {
    let mut c = C {
        diags: Vec::new(),
        keys,
        next: slot::FIXED,
        sensors: Vec::new(),
        uses: Uses::default(),
        need_press: false,
        params: Vec::new(),
        rand_sites: 0,
        taken: HashSet::new(),
    };
    if json_size(src, MAX_SOURCE_BYTES) > MAX_SOURCE_BYTES {
        c.err("", None, format!("effect is larger than {MAX_SOURCE_BYTES} bytes"));
        return Err(c.diags);
    }
    let Some(obj) = src.as_object() else {
        c.err("", None, "an effect must be a JSON object");
        return Err(c.diags);
    };
    for k in obj.keys() {
        if !TOP_KEYS.contains(&k.as_str()) {
            c.err(k.clone(), None, format!("unknown field `{k}`"));
        }
    }
    let name = obj.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    let name_ok = (2..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_'));
    if !name_ok {
        c.err("name", None, "name must be 2 to 40 characters of a-z, 0-9 and _, starting with a letter");
    }
    let text = |c: &mut C, k: &str, max: usize| -> Option<String> {
        match obj.get(k) {
            None => None,
            Some(Value::String(s)) if s.chars().count() <= max => Some(s.clone()),
            _ => {
                c.err(k, None, format!("{k} must be text of at most {max} characters"));
                None
            }
        }
    };
    let label = text(&mut c, "label", 60).filter(|s| !s.is_empty()).unwrap_or_else(|| name.clone());
    let description = text(&mut c, "description", 500).unwrap_or_default();

    let mut frame: Scope = HashMap::new();
    for (n, v) in CONSTS {
        frame.insert(n.into(), Sym::Const(v));
    }
    for (n, s) in FRAME_INPUTS {
        frame.insert(n.into(), Sym::Slot(s, Ty::Num));
    }
    let mut param_slots = Vec::new();
    match obj.get("params") {
        None => {}
        Some(Value::Array(a)) if a.len() <= MAX_PARAMS => {
            for (i, v) in a.iter().enumerate() {
                if let Some(p) = c.param(i, v) {
                    let ty = if p.kind == ParamKind::Color { Ty::Col } else { Ty::Num };
                    let s = c.alloc(ty);
                    let sym = if matches!(p.kind, ParamKind::Choice { .. }) { Sym::Choice(s, c.params.len()) } else { Sym::Slot(s, ty) };
                    frame.insert(p.name.clone(), sym);
                    param_slots.push(s);
                    c.params.push(p);
                }
            }
        }
        Some(_) => c.err("params", None, format!("params must be a list of at most {MAX_PARAMS} parameters")),
    }

    let let_items = c.named("let", obj.get("let"), MAX_LETS);
    let mut let_scope = frame.clone();
    for (n, _) in LED_INPUTS {
        let_scope.insert(n.into(), Sym::No("is a per-LED input; `let` runs once per frame, so use it in `vars` instead"));
    }
    for (n, _) in &let_items {
        let_scope.insert(n.clone(), Sym::No("is part of a dependency cycle"));
    }
    let mut lets = Vec::new();
    for i in c.order("let", &let_items) {
        let (n, e) = &let_items[i];
        if let Some(code) = c.compile(&format!("let.{n}"), e, &let_scope, None) {
            let slot = c.alloc(code.ty);
            let_scope.insert(n.clone(), Sym::Slot(slot, code.ty));
            lets.push(Assign { slot, code });
        } else {
            let_scope.insert(n.clone(), Sym::No("has an error"));
        }
    }
    for (n, _) in LED_INPUTS {
        let_scope.remove(n);
    }
    // Frame scope with lets, for emitter rate and particles.
    let mut frame_lets = let_scope.clone();
    for (n, _) in LED_INPUTS {
        frame_lets.insert(n.into(), Sym::No("is a per-LED input and can't be used here"));
    }

    let mut led = let_scope;
    for (n, s) in LED_INPUTS {
        led.insert(n.into(), Sym::Slot(s, Ty::Num));
    }

    // State: init sees per-LED inputs, next also sees every state's previous value.
    let mut state_items: Vec<(String, Option<Expr>, Option<Expr>)> = Vec::new();
    match obj.get("state") {
        None => {}
        Some(Value::Object(m)) if m.len() <= MAX_STATE => {
            for (k, v) in m {
                let path = format!("state.{k}");
                if !c.claim(&path, k) {
                    continue;
                }
                let Some(so) = v.as_object() else {
                    c.err(path, None, "state entries look like {\"init\": \"0\", \"next\": \"...\"}");
                    continue;
                };
                for f in so.keys() {
                    if f != "init" && f != "next" {
                        c.err(format!("{path}.{f}"), None, format!("unknown field `{f}`"));
                    }
                }
                let init = c.parse(&format!("{path}.init"), so.get("init").unwrap_or(&Value::from("0")));
                let next = match so.get("next") {
                    Some(v) => c.parse(&format!("{path}.next"), v),
                    None => {
                        c.err(format!("{path}.next"), None, "state needs a next expression");
                        None
                    }
                };
                state_items.push((k.clone(), init, next));
            }
        }
        Some(_) => c.err("state", None, format!("state must be an object of at most {MAX_STATE} entries")),
    }
    let state_base = c.next;
    let mut state_defs: Vec<(String, u16, Code, Option<Expr>)> = Vec::new();
    for (n, init, next) in state_items {
        let path = format!("state.{n}.init");
        if let Some(code) = init.and_then(|e| c.compile(&path, &e, &led, None)) {
            let slot = c.alloc(code.ty);
            state_defs.push((n, slot, code, next));
        }
    }
    let state_width = (c.next - state_base) as usize;
    for (n, slot, code, _) in &state_defs {
        led.insert(n.clone(), Sym::Slot(*slot, code.ty));
    }
    let mut state = Vec::new();
    for (n, slot, init, next) in state_defs {
        let path = format!("state.{n}.next");
        if let Some(code) = next.and_then(|e| c.compile(&path, &e, &led, Some(init.ty))) {
            state.push(StateDef { slot, init, next: code });
        }
    }

    let var_items = c.named("vars", obj.get("vars"), MAX_VARS);
    for (n, _) in &var_items {
        led.insert(n.clone(), Sym::No("is part of a dependency cycle"));
    }
    let mut vars = Vec::new();
    for i in c.order("vars", &var_items) {
        let (n, e) = &var_items[i];
        if let Some(code) = c.compile(&format!("vars.{n}"), e, &led, None) {
            let slot = c.alloc(code.ty);
            led.insert(n.clone(), Sym::Slot(slot, code.ty));
            vars.push(Assign { slot, code });
        } else {
            led.insert(n.clone(), Sym::No("has an error"));
        }
    }

    let emitter = obj.get("emitter").and_then(|v| c.emitter(v, &frame_lets));
    if obj.contains_key("emitter") && emitter.is_none() && c.diags.is_empty() {
        c.err("emitter", None, "emitter has errors");
    }
    let has_emitter = obj.contains_key("emitter");
    let top = |c: &mut C, k: &str, dflt: Option<&str>, ty: Ty| -> Option<Code> {
        match obj.get(k) {
            Some(v) => c.parse(k, v).and_then(|e| c.compile(k, &e, &led, Some(ty))),
            None => match dflt {
                Some(d) => c.parse(k, &Value::from(d)).and_then(|e| c.compile(k, &e, &led, Some(ty))),
                None => {
                    c.err(k, None, format!("an effect needs `{k}`"));
                    None
                }
            },
        }
    };
    let color = top(&mut c, "color", has_emitter.then_some("#000000"), Ty::Col);
    let alpha_default = if has_emitter && !obj.contains_key("color") { "0" } else { "1" };
    let alpha = top(&mut c, "alpha", Some(alpha_default), Ty::Num);

    if c.next as usize > 4000 {
        c.err("", None, "effect uses too many values");
    }
    if !c.diags.is_empty() {
        return Err(c.diags);
    }
    let (Some(color), Some(alpha)) = (color, alpha) else {
        return Err(vec![Diag { path: "color".into(), pos: None, message: "colour failed to compile".into() }]);
    };
    Ok(Inner {
        name,
        label,
        description,
        params: c.params,
        param_slots,
        uses: c.uses,
        sensors: c.sensors,
        env_size: c.next as usize,
        lets,
        state,
        state_base,
        state_width,
        vars,
        color,
        alpha,
        emitter,
        need_press: c.need_press,
    })
}
