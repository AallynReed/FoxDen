//! Effects written in FoxDen's effect language, kept in the config and in profiles.

use std::collections::{BTreeMap, BTreeSet};

use foxden_core::{Control, Effect, EffectInfo, Layer, LayerEffect, ParamInfo, Post, Scripts};
use foxden_script::{Diag, ParamKind, Program};
use serde_json::{Value, json};

pub const MAX_EFFECTS: usize = 64;

/// The key code of a key name, for `key("W")` in effects.
pub fn key(name: &str) -> Option<u32> {
    crate::mcp::key_code(&json!(name)).ok()
}

/// True when `name` is taken by a built-in effect or layer effect.
pub fn built_in(name: &str) -> bool {
    let kind = |v: Value| v["kind"].as_str().map(str::to_string);
    Effect::catalog().into_iter().filter_map(|i| kind(serde_json::to_value(i.default).ok()?)).any(|k| k == name)
        || Post::catalog().into_iter().filter_map(|i| kind(serde_json::to_value(i.default).ok()?)).any(|k| k == name)
        || name == "custom"
}

/// Compiles an effect and checks its name against the built-in ones.
pub fn check(src: &Value) -> Result<Program, Vec<Diag>> {
    let program = foxden_script::compile(src, &key)?;
    if built_in(program.name()) {
        return Err(vec![Diag {
            path: "name".into(),
            pos: None,
            message: format!("\"{}\" is the name of a built-in effect; choose another.", program.name()),
        }]);
    }
    Ok(program)
}

/// Every saved effect that compiles, and why the others don't.
pub fn compile_all(defs: &[Value]) -> (Vec<Program>, BTreeMap<String, String>) {
    let mut programs = Vec::new();
    let mut errors = BTreeMap::new();
    for def in defs {
        match check(def) {
            Ok(p) => programs.push(p),
            Err(diags) => {
                let name = def["name"].as_str().unwrap_or("?").to_string();
                let text: Vec<String> = diags.iter().map(ToString::to_string).collect();
                errors.insert(name, text.join("; "));
            }
        }
    }
    (programs, errors)
}

pub fn scripts(defs: &[Value]) -> (Scripts, BTreeMap<String, String>) {
    let (programs, errors) = compile_all(defs);
    (Scripts::new(programs), errors)
}

/// A catalogue entry for the UI and the AI tools, built from the effect's own params.
pub fn info(p: &Program) -> EffectInfo {
    let params = p
        .params()
        .iter()
        .map(|d| ParamInfo {
            name: d.name.clone().into(),
            label: d.label.clone().into(),
            control: match &d.kind {
                ParamKind::Range { min, max, step } => Control::Range { min: *min, max: *max, step: *step },
                ParamKind::Color => Control::Color,
                ParamKind::Toggle => Control::Toggle,
                ParamKind::Choice { options } => Control::Choice { options: options.iter().cloned().map(Into::into).collect() },
            },
        })
        .collect();
    EffectInfo {
        label: p.label().to_string().into(),
        default: Effect::Custom { name: p.name().to_string(), params: stored(p, &p.defaults()) },
        params,
    }
}

/// Param values as an effect keeps them: colours as [r, g, b] like built-in effects.
pub fn stored(p: &Program, values: &serde_json::Map<String, Value>) -> serde_json::Map<String, Value> {
    values
        .iter()
        .map(|(k, v)| {
            let colour = p.params().iter().any(|d| d.name == *k && d.kind == ParamKind::Color);
            let v = match v.as_str().and_then(|h| foxden_core::from_hex(h.trim_start_matches('#')).ok()) {
                Some(c) if colour && c.len() == 1 => json!(c[0]),
                _ => v.clone(),
            };
            (k.clone(), v)
        })
        .collect()
}

/// The names of the custom effects the lighting uses.
pub fn used<'a>(effect: &'a Effect, layers: &'a [Layer], overrides: impl Iterator<Item = &'a Effect>) -> BTreeSet<String> {
    let fills = layers.iter().filter_map(|l| match &l.effect {
        LayerEffect::Fill(e) => Some(e),
        LayerEffect::Post(_) => None,
    });
    std::iter::once(effect)
        .chain(overrides)
        .chain(fills)
        .filter_map(|e| match e {
            Effect::Custom { name, .. } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The saved definitions of `names`, for a profile to carry.
pub fn carried(defs: &[Value], names: &BTreeSet<String>) -> Vec<Value> {
    defs.iter().filter(|d| d["name"].as_str().is_some_and(|n| names.contains(n))).cloned().collect()
}

/// `defs` with `def` added, replacing one of the same name.
pub fn put(defs: &mut Vec<Value>, def: Value) -> Result<(), String> {
    let name = def["name"].as_str().unwrap_or_default().to_string();
    match defs.iter().position(|d| d["name"] == name.as_str()) {
        Some(i) => defs[i] = def,
        None if defs.len() >= MAX_EFFECTS => return Err(format!("At most {MAX_EFFECTS} custom effects can be saved.")),
        None => defs.push(def),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_compile_and_built_in_names_are_refused() {
        for src in foxden_script::EXAMPLES {
            let v: Value = serde_json::from_str(src).unwrap();
            let p = check(&v).unwrap_or_else(|e| panic!("{e:?}"));
            let info = info(&p);
            let round: Effect = serde_json::from_value(serde_json::to_value(&info.default).unwrap()).unwrap();
            assert_eq!(round, info.default);
        }
        let mut v: Value = serde_json::from_str(foxden_script::EXAMPLES[0]).unwrap();
        v["name"] = json!("rainbow");
        assert!(check(&v).is_err());
        assert!(built_in("glitter") && built_in("custom") && !built_in("my_snow"));
    }

    #[test]
    fn profiles_carry_only_what_they_use() {
        let defs = vec![json!({"name": "a"}), json!({"name": "b"})];
        let effect = Effect::Custom { name: "b".into(), params: Default::default() };
        let names = used(&effect, &[], std::iter::empty());
        assert_eq!(carried(&defs, &names), vec![json!({"name": "b"})]);
    }
}
