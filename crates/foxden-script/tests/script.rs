use std::collections::BTreeMap;

use foxden_script::*;
use serde_json::{Map, Value, json};

fn keys(name: &str) -> Option<u32> {
    match name {
        "Space" => Some(32),
        "Enter" => Some(13),
        "Esc" => Some(27),
        s if s.len() == 1 && s.chars().all(|c| c.is_ascii_alphanumeric()) => Some(s.as_bytes()[0] as u32),
        _ => None,
    }
}

fn frame<'a>(t: f32, temps: &'a BTreeMap<String, f32>, presses: &'a [PressIn]) -> FrameIn<'a> {
    FrameIn {
        t,
        dt: 1.0 / 30.0,
        level: 0.0,
        bands: [0.0; 16],
        temps,
        battery: f32::NAN,
        charging: false,
        hour: 12.0,
        presses,
    }
}

fn prog(v: Value) -> Program {
    match compile(&v, &keys) {
        Ok(p) => p,
        Err(d) => panic!("{v}: {d:?}"),
    }
}

fn errs(v: Value) -> Vec<Diag> {
    let d = validate(&v, &keys);
    assert!(!d.is_empty(), "expected errors for {v}");
    d
}

fn one(color: &str) -> Value {
    json!({"name": "test", "color": color})
}

/// Runs `n` frames on a 10x5 grid and returns the last output.
fn run_n(p: &Program, n: usize) -> Vec<Pixel> {
    let temps = BTreeMap::new();
    let leds = grid_leds(10, 5, 3);
    let mut inst = p.instance(&Map::new());
    let mut out = Vec::new();
    for k in 0..n {
        inst.run(&frame(k as f32 / 30.0, &temps, &[]), &leds, &mut out).unwrap();
    }
    out
}

fn check(expr: &str, expected: f32) {
    let src = format!("abs(({expr}) - ({expected})) < 0.001 ? #ffffff : #ff0000");
    let out = run_n(&prog(one(&src)), 1);
    assert_eq!(out[0].0, [255, 255, 255], "{expr} != {expected}");
}

#[test]
fn arithmetic_and_precedence() {
    check("1 + 2 * 3", 7.0);
    check("(1 + 2) * 3", 9.0);
    check("10 - 4 - 3", 3.0);
    check("-7 % 3", 2.0);
    check("2 < 3 && 3 < 2 || 1", 1.0);
    check("!0 + !5", 1.0);
    check("1 ? 2 : 3", 2.0);
    check("0 ? 2 : 0 ? 3 : 4", 4.0);
    check("if(1 > 2, 5, 6)", 6.0);
    check("3 == 3", 1.0);
    check("3 != 3", 0.0);
    check("1 / 0 > 1000", 1.0);
}

#[test]
fn functions() {
    check("sin(pi / 2)", 1.0);
    check("cos(0)", 1.0);
    check("abs(-2) + floor(1.7) + ceil(1.2) + round(2.5)", 2.0 + 1.0 + 2.0 + 3.0);
    check("fract(2.25)", 0.25);
    check("min(3, 1, 2) + max(3, 9, 2)", 10.0);
    check("clamp(5, 0, 1)", 1.0);
    check("mix(2, 4, 0.5)", 3.0);
    check("lerp(2, 4, 0.25)", 2.5);
    check("step(0.5, 0.6)", 1.0);
    check("smoothstep(0, 1, 0.5)", 0.5);
    check("pow(2, 10)", 1024.0);
    check("sqrt(16)", 4.0);
    check("exp(0) + log(1)", 1.0);
    check("atan2(1, 1)", std::f32::consts::FRAC_PI_4);
    check("hypot(3, 4)", 5.0);
    check("sign(-3)", -1.0);
    check("mod(-1, 4)", 3.0);
    check("tri(0.5) + tri(0)", 1.0);
    check("isnan(0 / 0) + isnan(1)", 1.0);
    check("fallback(0 / 0, 7)", 7.0);
    check("fallback(3, 7)", 3.0);
    check("r(rgb(0.25, 0.5, 0.75)) + g(rgb(0.25, 0.5, 0.75)) + b(rgb(0.25, 0.5, 0.75))", 1.5);
    check("r(hex('#ff0000')) + g(#00ff00) + b(rgb255(0, 0, 255))", 3.0);
    check("g(hsv(1 / 3, 1, 1))", 1.0);
    check("r(hsv(1, 1, 1))", 1.0);
    check("luma(grey(0.5))", 0.5);
    check("r(mix(#000000, #ffffff, 0.5))", 0.5);
    check("r(#ff0000 * 0.5 + #000000)", 0.5);
    check("g(#ffffff - #00ff00)", 0.0);
    check("r(gradient(0.5, #000000, #ffffff))", 0.5);
    check("r(gradient(2, #000000, #ffffff))", 1.0);
    check("r(palette(0.5, #000000, #ffffff))", 1.0);
    check("r(palette(0.75, #000000, #ffffff))", 0.5);
    check("hash(1, 2) == hash(1, 2)", 1.0);
    check("hash(1, 2) != hash(2, 1)", 1.0);
    check("noise(1, 2) >= 0 && noise(1, 2) <= 1 && fbm(0.3, 0.7, 2) >= 0", 1.0);
    check("noise(3, 4) == noise(3, 4)", 1.0);
    check("rand() >= 0 && rand() < 1", 1.0);
    check("device('kb') == device('kb')", 1.0);
    check("key('W')", 87.0);
    check("keyboard + strip", 8.0);
    check("band(3) + audio(0.5)", 0.0);
}

#[test]
fn type_errors_have_path_and_position() {
    let d = errs(one("x + #ff0000"));
    assert_eq!(d[0].path, "color");
    assert_eq!(d[0].pos, Some(2));
    let d = errs(one("hsv(#ff0000, 1, 1)"));
    assert_eq!(d[0].pos, Some(4));
    assert!(d[0].message.contains("number"));
    let d = errs(one("1 + 2"));
    assert!(d[0].message.contains("colour"), "{d:?}");
    let d = errs(json!({"name": "test", "color": "#000000", "alpha": "#ffffff"}));
    assert_eq!(d[0].path, "alpha");
    let d = errs(one("x > 0.5 ? #ffffff : 1"));
    assert!(d[0].message.contains("same type"));
    let d = errs(one("grey(1 +)"));
    assert_eq!((d[0].path.as_str(), d[0].pos), ("color", Some(8)));
    let d = errs(json!({"name": "test", "let": {"k": "sin(x)"}, "color": "grey(k)"}));
    assert_eq!(d[0].path, "let.k");
    assert!(d[0].message.contains("vars"));
}

#[test]
fn name_errors() {
    assert!(errs(one("grey(nope)"))[0].message.contains("unknown name"));
    assert!(errs(one("grey(sinn(1))"))[0].message.contains("unknown function"));
    assert!(errs(one("grey(key('NoSuchKey'))"))[0].message.contains("unknown key"));
    assert!(errs(one("grey(sin)"))[0].message.contains("function"));
    assert!(errs(one("grey(sin(1, 2))"))[0].message.contains("takes 1"));
    assert!(errs(one("grey('W')"))[0].message.contains("quotes"));
    assert_eq!(errs(json!({"name": "Bad Name", "color": "#000000"}))[0].path, "name");
    assert_eq!(errs(json!({"name": "ok", "colour": "#000000", "color": "#000000"}))[0].path, "colour");
    assert!(!errs(json!({"name": "ok"})).is_empty());
}

#[test]
fn params_reserved_and_checked() {
    for n in ["name", "kind", "x", "t", "pi", "size"] {
        let d = errs(json!({"name": "test", "params": [{"name": n, "type": "toggle"}], "color": "#000000"}));
        assert_eq!(d[0].path, "params[0].name", "{n}");
    }
    let d = errs(json!({"name": "test", "params": [{"name": "a", "type": "range", "min": 1, "max": 0}], "color": "#000000"}));
    assert_eq!(d[0].path, "params[0].max");
    let d = errs(json!({"name": "test", "params": [{"name": "a", "type": "range", "min": 0, "max": 1, "default": 5}], "color": "#000000"}));
    assert_eq!(d[0].path, "params[0].default");
    let d = errs(json!({"name": "test", "params": [{"name": "a", "type": "slider"}], "color": "#000000"}));
    assert_eq!(d[0].path, "params[0].type");
    let d = errs(json!({"name": "test", "params": [{"name": "a", "type": "toggle"}, {"name": "a", "type": "toggle"}], "color": "#000000"}));
    assert_eq!(d[0].path, "params[1].name");
}

#[test]
fn defaults_and_clamping() {
    let p = prog(json!({
        "name": "test",
        "params": [
            {"name": "v", "type": "range", "min": 0, "max": 1, "default": 0.5},
            {"name": "c", "type": "color", "default": "#00ff00"},
            {"name": "m", "type": "choice", "options": ["a", "b", "c"], "default": "b"},
            {"name": "on", "type": "toggle", "default": true}
        ],
        "color": "rgb(v, m / 2, on) + c * 0"
    }));
    let d = p.defaults();
    assert_eq!(d["v"], json!(0.5));
    assert_eq!(d["c"], json!("#00ff00"));
    assert_eq!(d["m"], json!("b"));
    assert_eq!(d["on"], json!(true));
    assert_eq!(p.params().len(), 4);
    assert_eq!(p.params()[0].kind, ParamKind::Range { min: 0.0, max: 1.0, step: 0.01 });
    let leds = grid_leds(1, 1, 6);
    let temps = BTreeMap::new();
    let run = |vals: Value| {
        let mut i = p.instance(vals.as_object().unwrap());
        let mut out = Vec::new();
        i.run(&frame(0.0, &temps, &[]), &leds, &mut out).unwrap();
        out[0].0
    };
    assert_eq!(run(json!({})), [128, 128, 255]);
    assert_eq!(run(json!({"v": 7, "m": "c", "on": false})), [255, 255, 0]);
    assert_eq!(run(json!({"v": -3, "m": 0, "on": 0})), [0, 0, 0]);
    assert_eq!(run(json!({"v": "lots", "m": "zzz", "on": "yes"})), [128, 128, 255]);
    assert_eq!(run(json!({"m": 99})), [128, 255, 255]);

    let p = prog(json!({"name": "test", "params": [{"name": "c", "type": "color"}], "color": "c"}));
    let mut i = p.instance(json!({"c": [255, 0, 0]}).as_object().unwrap());
    let mut out = Vec::new();
    i.run(&frame(0.0, &temps, &[]), &leds, &mut out).unwrap();
    assert_eq!(out[0].0, [255, 0, 0]);
    i.set_values(json!({"c": "#0000ff"}).as_object().unwrap());
    i.run(&frame(0.0, &temps, &[]), &leds, &mut out).unwrap();
    assert_eq!(out[0].0, [0, 0, 255]);
}

#[test]
fn choice_compare_by_name() {
    let p = json!({"name": "test", "params": [{"name": "mode", "type": "choice", "options": ["calm", "storm"]}], "color": "mode == 'storm' ? #ffffff : #000000"});
    let out = run_n(&prog(p), 1);
    assert_eq!(out[0].0, [0, 0, 0]);
    let d = errs(json!({"name": "test", "params": [{"name": "mode", "type": "choice", "options": ["calm"]}], "color": "mode == 'wild' ? #ffffff : #000000"}));
    assert_eq!(d[0].pos, Some(8));
    assert!(d[0].message.contains("calm"));
}

#[test]
fn lets_and_vars_in_any_order() {
    let p = prog(json!({
        "name": "test",
        "let": {"a": "b * 2", "b": "0.25"},
        "vars": {"m": "n + a", "n": "0"},
        "color": "grey(m)"
    }));
    assert_eq!(run_n(&p, 1)[0].0, [128, 128, 128]);
    let d = errs(json!({"name": "test", "let": {"a": "b", "b": "a"}, "color": "grey(a)"}));
    assert!(d.iter().any(|d| d.path == "let.a" && d.message.contains("itself")), "{d:?}");
    assert!(errs(json!({"name": "test", "vars": {"a": "a + 1"}, "color": "grey(a)"}))[0].message.contains("itself"));
}

#[test]
fn state_persists_across_frames_and_resets() {
    let p = prog(json!({
        "name": "test",
        "state": {"n": {"init": "0", "next": "n + 1"}, "c": {"init": "#000000", "next": "c + grey(0.1)"}},
        "color": "rgb(n / 10, r(c), 0)"
    }));
    let out = run_n(&p, 4);
    assert_eq!(out[0].0, [102, 102, 0]);

    let temps = BTreeMap::new();
    let mut inst = p.instance(&Map::new());
    let mut out = Vec::new();
    for _ in 0..5 {
        inst.run(&frame(0.0, &temps, &[]), &grid_leds(2, 1, 6), &mut out).unwrap();
    }
    assert_eq!(out[0].0[0], 128);
    inst.run(&frame(0.0, &temps, &[]), &grid_leds(3, 1, 6), &mut out).unwrap();
    assert_eq!(out[0].0[0], 26);
    inst.run(&frame(0.0, &temps, &[]), &grid_leds(3, 1, 6), &mut out).unwrap();
    inst.reset();
    inst.run(&frame(0.0, &temps, &[]), &grid_leds(3, 1, 6), &mut out).unwrap();
    assert_eq!(out[0].0[0], 26);
}

#[test]
fn state_updates_are_simultaneous() {
    let p = prog(json!({
        "name": "test",
        "state": {"a": {"init": "1", "next": "b"}, "b": {"init": "0", "next": "a"}},
        "color": "rgb(a, b, 0)"
    }));
    assert_eq!(run_n(&p, 1)[0].0, [0, 255, 0]);
    assert_eq!(run_n(&p, 2)[0].0, [255, 0, 0]);
}

#[test]
fn nan_and_infinity_are_safe() {
    let out = run_n(&prog(one("rgb(0 / 0, 1, 1)")), 1);
    assert_eq!(out[0], ([0, 0, 0], 0.0));
    let out = run_n(&prog(json!({"name": "test", "color": "#ffffff", "alpha": "1 / 0"})), 1);
    assert_eq!(out[0], ([0, 0, 0], 0.0));
    let out = run_n(&prog(one("grey(log(-1)) + grey(sqrt(-1))")), 1);
    assert_eq!(out[0], ([0, 0, 0], 0.0));
    let out = run_n(&prog(one("grey(mod(5, 0)) * pow(0, -1)")), 1);
    assert_eq!(out[0].1, 0.0);
    let p = prog(json!({"name": "test", "state": {"s": {"init": "0.5", "next": "s / 0 * 0"}}, "color": "grey(s)"}));
    assert_eq!(run_n(&p, 3)[0], ([128, 128, 128], 1.0));
    let p = prog(json!({"name": "test", "color": "grey(battery)"}));
    assert!(p.uses().battery);
    assert_eq!(run_n(&p, 1)[0], ([0, 0, 0], 0.0));
    check("fallback(temp('none'), 3)", 3.0);
    check("isnan(luma(gradient(0 / 0, #ffffff, #000000)))", 1.0);
}

fn emitter(extra: Value) -> Value {
    let mut e = json!({"max": 10, "rate": "1000", "spawn": {"x": "0.5", "y": "0.5", "life": "0.1", "size": "0.1"}});
    for (k, v) in extra.as_object().unwrap() {
        e[k] = v.clone();
    }
    json!({"name": "test", "emitter": e})
}

#[test]
fn emitter_spawn_update_kill_and_max() {
    let p = prog(emitter(json!({})));
    assert!(p.has_particles());
    let temps = BTreeMap::new();
    let leds = grid_leds(10, 10, 5);
    let mut inst = p.instance(&Map::new());
    let mut out = Vec::new();
    inst.run(&frame(0.0, &temps, &[]), &leds, &mut out).unwrap();
    assert_eq!(inst.particles(), 10);
    // Centre LEDs see the particles; corners don't.
    assert!(out[55].1 > 0.5, "{:?}", out[55]);
    assert_eq!(out[0].1, 0.0);
    for k in 1..4 {
        inst.run(&frame(k as f32 / 30.0, &temps, &[]), &leds, &mut out).unwrap();
        assert_eq!(inst.particles(), 10);
    }
    // life 0.1 s: the first batch is gone after 3 frames and replaced.
    let p = prog(emitter(json!({"rate": "0"})));
    let mut inst = p.instance(&Map::new());
    inst.run(&frame(0.0, &temps, &[]), &leds, &mut out).unwrap();
    assert_eq!(inst.particles(), 0);

    let p = prog(emitter(json!({"rate": "30", "spawn": {"life": "10", "y": "0.1"}, "update": {"y": "y + 0.1"}, "alive": "y < 0.45"})));
    let mut inst = p.instance(&Map::new());
    let mut counts = Vec::new();
    for k in 0..6 {
        inst.run(&frame(k as f32 / 30.0, &temps, &[]), &leds, &mut out).unwrap();
        counts.push(inst.particles());
    }
    assert_eq!(counts, [1, 2, 3, 4, 4, 4]);
}

#[test]
fn emitter_custom_fields_and_errors() {
    let p = prog(emitter(json!({"spawn": {"hue": "0.3", "life": "5"}, "update": {"hue": "hue + 0.1"}, "color": "hsv(hue, 1, 1)"})));
    assert!(p.has_particles());
    let d = errs(emitter(json!({"update": {"zz": "1"}})));
    assert_eq!(d[0].path, "emitter.update.zz");
    let d = errs(emitter(json!({"spawn": {"age": "1"}})));
    assert_eq!(d[0].path, "emitter.spawn.age");
    let d = errs(emitter(json!({"max": 5000})));
    assert_eq!(d[0].path, "emitter.max");
    let d = errs(emitter(json!({"color": "1"})));
    assert_eq!(d[0].path, "emitter.color");
    let d = errs(emitter(json!({"update": {"x": "x + index"}})));
    assert!(d[0].message.contains("per-LED"));
}

#[test]
fn particles_draw_over_background() {
    let v = json!({"name": "test", "color": "#0000ff", "emitter": {"max": 1, "rate": "1000", "spawn": {"size": "0.2", "life": "5"}, "color": "#ff0000"}});
    let out = run_n(&prog(v), 1);
    let leds = grid_leds(10, 5, 3);
    let centre = leds.iter().position(|l| (l.x - 0.55).abs() < 0.01 && (l.y - 0.5).abs() < 0.01).unwrap();
    assert!(out[centre].0[0] > 200 && out[centre].0[2] < 60, "{:?}", out[centre]);
    assert_eq!(out[centre].1, 1.0);
    assert_eq!(out[0], ([0, 0, 255], 1.0));
}

#[test]
fn budget_exceeded_is_an_error() {
    let p = prog(one("hsv(fbm(x, y, t) + fbm(y, x, t) + fbm(x, t, y), 1, 1)"));
    let temps = BTreeMap::new();
    let leds = grid_leds(40, 20, 3);
    let mut inst = p.instance(&Map::new());
    let mut out = Vec::new();
    inst.run(&frame(0.0, &temps, &[]), &leds, &mut out).unwrap();
    inst.set_budget(1000);
    let e = inst.run(&frame(0.0, &temps, &[]), &leds, &mut out).unwrap_err();
    assert!(e.contains("budget"));
    assert_eq!(out.len(), leds.len());
    assert!(out.iter().all(|o| *o == ([0, 0, 0], 0.0)));
    inst.set_budget(DEFAULT_BUDGET);
    inst.run(&frame(0.0, &temps, &[]), &leds, &mut out).unwrap();

    let p = prog(json!({"name": "test", "emitter": {"max": 512, "rate": "100000", "spawn": {"size": "1", "life": "9"}}}));
    let mut inst = p.instance(&Map::new());
    inst.set_budget(20_000);
    assert!(inst.run(&frame(0.0, &temps, &[]), &leds, &mut out).is_err());
}

#[test]
fn caps() {
    let deep = format!("grey({}1{})", "(".repeat(40), ")".repeat(40));
    assert!(errs(one(&deep))[0].message.contains("nested"));
    let long = format!("grey({})", vec!["1"; 600].join("+"));
    assert!(errs(one(&long))[0].message.contains("longer"));
    let big = json!({"name": "test", "description": "a".repeat(20_000), "color": "#000000"});
    assert!(errs(big)[0].message.contains("larger"));
    let lets: Map<String, Value> = (0..40).map(|i| (format!("l{i}"), json!("1"))).collect();
    assert!(errs(json!({"name": "test", "let": lets, "color": "#000000"}))[0].message.contains("at most"));
    let params: Vec<Value> = (0..20).map(|i| json!({"name": format!("p{i}"), "type": "toggle"})).collect();
    assert_eq!(errs(json!({"name": "test", "params": params, "color": "#000000"}))[0].path, "params");
    let many = format!("min({})", vec!["1"; 20].join(","));
    assert!(errs(one(&format!("grey({many})")))[0].message.contains("too many"));
    // A deeply nested value built in code is rejected by size, without recursion.
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let mut v = json!(1);
            for _ in 0..6000 {
                v = json!([v]);
            }
            let v = json!({"name": "test", "color": "#000000", "x": v});
            assert!(!validate(&v, &keys).is_empty());
        })
        .unwrap()
        .join()
        .unwrap();
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

#[test]
fn garbage_never_panics() {
    let alphabet: Vec<char> = "xyt()+-*/%<>=!&|?:,.#'\"0123456789abcdefsinhvrgbmx_ €ü\u{0}".chars().collect();
    let words = ["sin(", "hsv(", "x", "y", "t", "?", ":", "(", ")", "#ff00ff", "'W'", "key(", ",", "1e38", "*", "-", "!", "palette(", "gradient(", "ripple(", "temp(", "noise(", "rand()", "&&", "1/0"];
    let mut r = Lcg(12345);
    let temps = BTreeMap::new();
    let leds = grid_leds(4, 2, 3);
    let mut out = Vec::new();
    for i in 0..4000 {
        let len = (r.next() % 60) as usize;
        let s: String = if i % 2 == 0 {
            (0..len).map(|_| alphabet[(r.next() as usize) % alphabet.len()]).collect()
        } else {
            (0..len / 3).map(|_| words[(r.next() as usize) % words.len()]).collect::<Vec<_>>().join(" ")
        };
        for v in [one(&s), json!({"name": "test", "color": "#000000", "alpha": s}), emitter(json!({"update": {"x": s}}))] {
            if let Ok(p) = compile(&v, &keys) {
                let mut inst = p.instance(&Map::new());
                for k in 0..2 {
                    let _ = inst.run(&frame(k as f32, &temps, &[]), &leds, &mut out);
                }
            }
        }
    }
    for v in [json!(null), json!([]), json!("x"), json!({"name": 3}), json!({"name": "ab", "params": "x"}), json!({"name": "ab", "params": [1, null, {"type": "range"}]}), json!({"name": "ab", "state": {"s": 1}, "color": []}), json!({"name": "ab", "emitter": [], "color": {}}), json!({"name": "ab", "emitter": {"spawn": 1, "update": [], "rate": {}}})] {
        assert!(!validate(&v, &keys).is_empty());
    }
}

#[test]
fn rand_is_deterministic() {
    let p = prog(json!({"name": "test", "color": "grey(rand())", "emitter": {"rate": "60", "spawn": {"x": "rand()", "y": "rand()", "size": "0.1"}}}));
    assert_eq!(run_n(&p, 20), run_n(&p, 20));
    let a = run_n(&p, 1);
    assert!(a.windows(2).any(|w| w[0] != w[1]));
}

#[test]
fn uses_and_sensors() {
    let p = prog(one("grey(level + band(1) + press + temp('cpu/package') + temp('gpu') + hour)"));
    let u = p.uses();
    assert!(u.audio && u.keys && u.temps && u.clock && !u.battery);
    assert_eq!(p.sensors(), ["cpu/package", "gpu"]);
    assert_eq!(prog(one("grey(x)")).uses(), Uses::default());
}

#[test]
fn presses_and_ripple() {
    let p = prog(json!({"name": "test", "state": {"h": {"init": "0", "next": "max(h - dt, press)"}}, "color": "rgb(h, ripple(1, 0.1, 2), key == key('W'))"}));
    let temps = BTreeMap::new();
    let mut leds = grid_leds(10, 1, 3);
    leds[2].key = 87;
    let presses = [PressIn { x: 0.25, y: 0.5, age: 0.0, hw: 0.05, hh: 0.5 }];
    let mut inst = p.instance(&Map::new());
    let mut out = Vec::new();
    inst.run(&frame(0.0, &temps, &presses), &leds, &mut out).unwrap();
    assert_eq!(out[2].0, [255, 255, 255]);
    assert_eq!(out[5].0, [0, 0, 0]);
    inst.run(&frame(0.1, &temps, &[]), &leds, &mut out).unwrap();
    assert!(out[2].0[0] > 240 && out[2].0[0] < 255);
    let later = [PressIn { age: 0.3, ..presses[0] }];
    inst.run(&frame(0.3, &temps, &later), &leds, &mut out).unwrap();
    assert!(out[5].0[1] > 200, "{:?}", out[5]);
}

#[test]
fn beat_and_audio() {
    let p = prog(one("rgb(beat, audio(0), band(15))"));
    let temps = BTreeMap::new();
    let leds = grid_leds(1, 1, 3);
    let mut inst = p.instance(&Map::new());
    let mut out = Vec::new();
    let mut f = frame(0.0, &temps, &[]);
    for k in 0..30 {
        f.t = k as f32 / 30.0;
        f.level = 0.05;
        inst.run(&f, &leds, &mut out).unwrap();
    }
    assert!(out[0].0[0] < 20);
    f.level = 0.9;
    f.bands[0] = 1.0;
    f.bands[15] = 0.5;
    inst.run(&f, &leds, &mut out).unwrap();
    assert_eq!(out[0].0, [255, 255, 128]);
}

#[test]
fn preview_shape() {
    let p = prog(serde_json::from_str(EXAMPLES[0]).unwrap());
    let temps = BTreeMap::new();
    let leds = grid_leds(8, 4, 3);
    let base = frame(0.0, &temps, &[]);
    let r = preview(&p, &Map::new(), &leds, &[0.0, 1.0, 2.5], &base).unwrap();
    assert_eq!(r.len(), 3);
    assert!(r.iter().all(|f| f.len() == leds.len()));
    assert!(preview(&p, &Map::new(), &leds, &[99.0], &base).is_err());
    assert!(preview(&p, &Map::new(), &leds, &[f32::NAN], &base).is_err());
}

fn lit(out: &[Pixel]) -> bool {
    out.iter().any(|(c, a)| *a > 0.0 && c.iter().any(|v| *v > 10))
}

#[test]
fn examples_compile_and_light_up() {
    let mut temps = BTreeMap::new();
    temps.insert("cpu/package".to_string(), 70.0);
    let presses = [PressIn { x: 0.5, y: 0.5, age: 0.2, hw: 0.04, hh: 0.1 }];
    let leds = grid_leds(24, 8, 3);
    let mut names = Vec::new();
    for src in EXAMPLES {
        let p = prog(serde_json::from_str(src).unwrap());
        names.push(p.name().to_string());
        assert!(!p.label().is_empty() && !p.description().is_empty());
        let mut inst = p.instance(&p.defaults());
        let mut out = Vec::new();
        for k in 0..90 {
            let mut f = frame(k as f32 / 30.0, &temps, &presses);
            f.level = 0.5;
            f.bands = [0.6; 16];
            inst.run(&f, &leds, &mut out).unwrap();
        }
        assert!(lit(&out), "{} is dark", p.name());
    }
    assert_eq!(names, ["snowdrift", "campfire", "audio_bars", "temp_gauge", "key_ripple", "northern_lights"]);
}

#[test]
fn snow_piles_up() {
    let p = prog(serde_json::from_str(EXAMPLES[0]).unwrap());
    let temps = BTreeMap::new();
    let leds = grid_leds(24, 8, 3);
    let mut inst = p.instance(json!({"density": 3}).as_object().unwrap());
    let mut out = Vec::new();
    for k in 0..30 * 20 {
        inst.run(&frame(k as f32 / 30.0, &temps, &[]), &leds, &mut out).unwrap();
    }
    assert!(inst.particles() > 50);
    let bottom: u32 = out[leds.len() - 24..].iter().map(|o| o.0[0] as u32).sum();
    let top: u32 = out[..24].iter().map(|o| o.0[0] as u32).sum();
    assert!(bottom > top * 2, "bottom {bottom} top {top}");
}

#[test]
fn temp_gauge_without_sensor_pulses() {
    let p = prog(serde_json::from_str(EXAMPLES[3]).unwrap());
    let out = run_n(&p, 10);
    assert!(out.iter().all(|o| o.0[2] > o.0[0]));
}

fn json_blocks(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        match (&mut cur, line.trim_end()) {
            (None, "```json") => cur = Some(String::new()),
            (Some(_), "```") => v.push(cur.take().unwrap()),
            (Some(s), l) => {
                s.push_str(l);
                s.push('\n');
            }
            _ => {}
        }
    }
    v
}

#[test]
fn doc_examples_compile() {
    for (file, text) in [("README.md", include_str!("../README.md")), ("guide.txt", GUIDE)] {
        let blocks = json_blocks(text);
        assert!(blocks.len() >= 5, "{file} has {} json blocks", blocks.len());
        for b in blocks {
            let v: Value = serde_json::from_str(&b).unwrap_or_else(|e| panic!("{file}: {e}\n{b}"));
            let p = prog(v);
            run_n(&p, 3);
        }
    }
}

#[test]
fn send_and_sync() {
    fn send<T: Send>() {}
    fn sync<T: Sync>() {}
    send::<Program>();
    sync::<Program>();
    send::<Instance>();
}

#[test]
#[ignore]
fn bench_600_leds_200_particles() {
    let p = prog(serde_json::from_str(EXAMPLES[0]).unwrap());
    let temps = BTreeMap::new();
    let leds = grid_leds(30, 20, 3);
    let mut inst = p.instance(json!({"density": 3}).as_object().unwrap());
    let mut out = Vec::new();
    for k in 0..300 {
        inst.run(&frame(k as f32 / 30.0, &temps, &[]), &leds, &mut out).unwrap();
    }
    let n = 300;
    let start = std::time::Instant::now();
    for k in 0..n {
        inst.run(&frame(10.0 + k as f32 / 30.0, &temps, &[]), &leds, &mut out).unwrap();
    }
    let per = start.elapsed() / n;
    println!("{} particles, {} LEDs: {per:?} per frame", inst.particles(), leds.len());
}
