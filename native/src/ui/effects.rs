use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, VecModel};
use tauri::AppHandle;

use super::effects_keys::{KEY_GROUPS, key_name, key_short, on_pad, vk_from_text};
use super::{
    AppWindow, CheckRow, CustomRow, DevLayer, EParam, EffectPick, EffectsPage, GroupOption, KeyCap, LayerRow, LightDev, StagePage,
    StopRow, Tile, View, fill, report, s, shared, tr, with_view, with_win,
};
use crate::{commands, key_maps};

const PRESETS: [(&str, &str); 10] = [
    ("Red", "#FF0000"),
    ("Orange", "#FF6A00"),
    ("Yellow", "#FFD000"),
    ("Green", "#00C850"),
    ("Cyan", "#00C8FF"),
    ("Blue", "#0050FF"),
    ("Violet", "#963CFF"),
    ("Pink", "#FF3CA0"),
    ("White", "#FFFFFF"),
    ("Black", "#000000"),
];
const BLENDS: [&str; 10] =
    ["normal", "add", "screen", "multiply", "tint", "overlay", "lighten", "darken", "difference", "soft_light"];
const MASKS: [&str; 5] = ["none", "region", "gradient", "keys", "devices"];
const SOURCES: [(&str, &str); 7] = [
    ("", "Nothing"),
    ("audio", "Sound level"),
    ("band", "Sound band"),
    ("beat", "Beat"),
    ("sensor", "Temperature"),
    ("layer", "Another layer"),
    ("battery", "Battery"),
];
const SCOPES: [&str; 3] = ["all", "keyboards", "chosen"];
const WHENS: [(&str, &str); 4] = [
    ("always", "Always"),
    ("running", "App is open"),
    ("front", "App is in front"),
    ("battery_low", "Battery is low"),
];
const MAX_STAGES: usize = 8;

#[derive(Default)]
struct Hist {
    steps: Vec<Step>,
    at: i32,
    quiet: u32,
    sent: Option<Value>,
    stamp: Option<Instant>,
}

#[derive(Clone)]
struct Step {
    state: Value,
    label: String,
    key: String,
}

struct Ed {
    device: String,
    hovering: i32,
    device_ids: Vec<String>,
    sel: i32,
    search: String,
    shown: Vec<String>,
    last_used: HashMap<String, Value>,
    last_layer: HashMap<String, Value>,
    add_kinds: Vec<Option<(bool, String)>>,
    bad: String,
    problem: (String, String),
    picker: String,
    picker_for: String,
    hsv: [f32; 3],
    rgb: [u8; 3],
    before: [u8; 3],
    picker_bad: i32,
    picker_problem: String,
    recent: Vec<[u8; 3]>,
    stops_at: Option<(String, String)>,
    stops_bad: i32,
    stops_problem: String,
    sensor_ids: Vec<String>,
    battery_keys: Vec<String>,
    layer_battery_keys: Vec<String>,
    mod_sensor_ids: Vec<String>,
    mod_battery_keys: Vec<String>,
    mod_layers: Vec<Option<usize>>,
    mod_targets: Vec<String>,
    stops_max: f64,
    stops_level: bool,
    show_pad: bool,
    brush: [u8; 3],
    erase: bool,
    painting: BTreeMap<u32, [u8; 3]>,
    paint_layer: i32,
    paint_name: String,
    map_name: String,
    sent_at: Option<Instant>,
    stroke: Option<bool>,
    cursor: u32,
    note: String,
    code: String,
    copy_tick: i32,
    code_reset: i32,
    focus_tick: i32,
    app_typed: String,
    app_list: Vec<String>,
    app_asked: Option<Instant>,
    hist: Hist,
}

impl Default for Ed {
    fn default() -> Self {
        Ed {
            device: String::new(),
            hovering: -1,
            device_ids: Vec::new(),
            sel: -1,
            search: String::new(),
            shown: Vec::new(),
            last_used: HashMap::new(),
            last_layer: HashMap::new(),
            add_kinds: Vec::new(),
            bad: String::new(),
            problem: Default::default(),
            picker: String::new(),
            picker_for: String::new(),
            hsv: [0.0; 3],
            rgb: [0; 3],
            before: [0; 3],
            picker_bad: -1,
            picker_problem: String::new(),
            recent: Vec::new(),
            stops_at: None,
            stops_bad: -1,
            stops_problem: String::new(),
            sensor_ids: Vec::new(),
            battery_keys: Vec::new(),
            layer_battery_keys: Vec::new(),
            mod_sensor_ids: Vec::new(),
            mod_battery_keys: Vec::new(),
            mod_layers: Vec::new(),
            mod_targets: Vec::new(),
            stops_max: 150.0,
            stops_level: false,
            show_pad: false,
            brush: [255, 106, 0],
            erase: false,
            painting: BTreeMap::new(),
            paint_layer: -1,
            paint_name: String::new(),
            map_name: String::new(),
            sent_at: None,
            stroke: None,
            cursor: 0x41,
            note: String::new(),
            code: String::new(),
            copy_tick: 0,
            code_reset: 0,
            focus_tick: 0,
            app_typed: String::new(),
            app_list: Vec::new(),
            app_asked: None,
            hist: Hist { at: -1, ..Default::default() },
        }
    }
}

thread_local! {
    static ED: RefCell<Ed> = RefCell::new(Ed::default());
}

fn ed<R>(f: impl FnOnce(&mut Ed) -> R) -> R {
    ED.with_borrow_mut(f)
}

fn redraw(app: &AppHandle) {
    with_view(|v| with_win(|w| apply(w, app, v)));
}

pub fn bind(w: &AppWindow, app: &AppHandle) {
    let g = w.global::<EffectsPage>();

    let a = app.clone();
    g.on_select_layer(move |i| select_layer(&a, i));
    let a = app.clone();
    g.on_toggle_layer(move |i| {
        edit_layers(&a, |l| {
            if let Some(layer) = l.get_mut(i as usize) {
                layer["enabled"] = json!(!layer["enabled"].as_bool().unwrap_or(true));
            }
        })
    });
    let a = app.clone();
    g.on_move_layer(move |from, to| move_layer(&a, from, to));
    let a = app.clone();
    g.on_add_layer(move |i| add_layer(&a, i));

    let a = app.clone();
    g.on_edit_device(move |i| {
        ed(|e| e.device = (i as usize).checked_sub(1).and_then(|i| e.device_ids.get(i)).cloned().unwrap_or_default());
        redraw(&a);
    });
    let a = app.clone();
    g.on_follow_main(move || {
        let id = ed(|e| e.device.clone());
        with_view(|v| {
            if let Some(o) = v.snap["overrides"].as_object_mut() {
                o.remove(&id);
            }
        });
        report(commands::set_override(a.clone(), shared(&a), id, None));
        redraw(&a);
    });
    let a = app.clone();
    g.on_pick_device(move |id| {
        with_view(|v| v.canvas.selected = (!id.is_empty()).then(|| id.to_string()));
        super::refresh(&a);
    });
    let a = app.clone();
    g.on_make_own(move || {
        let effect = with_view(|v| v.effect.clone());
        set_edited(&a, effect);
    });
    let a = app.clone();
    g.on_dev_layer(move |i, on| {
        let id = ed(|e| e.device.clone());
        if id.is_empty() {
            return;
        }
        edit_layers(&a, |l| {
            if let Some(layer) = l.get_mut(i as usize) {
                let mut out: Vec<Value> = layer["exclude"].as_array().cloned().unwrap_or_default();
                out.retain(|x| x != id.as_str());
                if !on {
                    out.push(json!(id));
                }
                layer["exclude"] = json!(out);
            }
        });
    });
    g.on_hover_layer(|i| {
        let sel = ed(|e| {
            e.hovering = i;
            e.sel
        });
        with_view(|v| {
            let ids = usize::try_from(if i < 0 { sel } else { i }).map(|i| cover_ids(v, i)).unwrap_or_default();
            if v.canvas.cover != ids {
                v.canvas.cover = ids;
                with_win(|w| super::stage::redraw(w, v));
            }
        });
    });
    let a = app.clone();
    g.on_search_changed(move |t| {
        ed(|e| e.search = t.to_string());
        redraw(&a);
    });
    let a = app.clone();
    g.on_search_key(move |key| search_key(&a, &key).into());
    let a = app.clone();
    g.on_pick_effect(move |kind| choose_effect(&a, &kind));
    let a = app.clone();
    g.on_pick_step(move |by| {
        let (shown, kind) = (ed(|e| e.shown.clone()), with_view(|v| key_of(&edited(v))));
        let at = shown.iter().position(|k| *k == kind);
        let next = match at {
            Some(i) => (i as i32 + by).clamp(0, shown.len() as i32 - 1) as usize,
            None => 0,
        };
        if let Some(k) = shown.get(next) {
            choose_effect(&a, k);
        }
    });
    let a = app.clone();
    g.on_reset_effect(move || {
        if let Some(e) = with_view(|v| entry(v, "effect")) {
            set_edited(&a, e["default"].clone());
        }
    });
    let a = app.clone();
    g.on_randomise_effect(move || {
        if let Some(effect) = with_view(randomised) {
            set_edited(&a, effect);
        }
    });

    let a = app.clone();
    g.on_set_range(move |target, name, v| {
        clear_bad_of(&format!("{target}:{name}"));
        set_param(&a, &target, &name, json!(v));
    });
    let a = app.clone();
    g.on_range_text(move |target, name, text| range_text(&a, &target, &name, &text));
    let a = app.clone();
    g.on_set_toggle(move |target, name, v| set_param(&a, &target, &name, json!(v)));
    let a = app.clone();
    g.on_set_text(move |target, name, text| set_text(&a, &target, &name, &text));
    let a = app.clone();
    g.on_set_choice(move |target, name, i| {
        if target == "mod" {
            return mod_choice(&a, &name, i as usize);
        }
        let value = with_view(|v| {
            let e = entry(v, &target)?;
            let p = e["params"].as_array()?.iter().find(|p| p["name"] == name.as_str())?.clone();
            match p["control"]["type"].as_str()? {
                "sensor" => ed(|e| e.sensor_ids.get(i as usize).map(|id| json!(id))),
                "battery" => ed(|e| e.battery_keys.get(i as usize).map(|key| json!(key))),
                _ => p["control"]["options"].get(i as usize).cloned(),
            }
        });
        if let Some(value) = value {
            set_param(&a, &target, &name, value);
        }
    });
    let a = app.clone();
    g.on_clear_bad(move || {
        ed(|e| {
            e.bad.clear();
            e.problem = Default::default();
            e.stops_bad = -1;
            e.stops_problem.clear();
        });
        redraw(&a);
    });

    let a = app.clone();
    g.on_set_layer_kind(move |i| {
        let Some(Some((post, kind))) = with_view(|v| layer_kinds(&a, v).1.get(i as usize).cloned()) else {
            return;
        };
        let info = with_view(|v| find_entry(v, post, &kind));
        let effect = ed(|e| e.last_layer.get(&kind).cloned()).or_else(|| info.as_ref().map(|e| e["default"].clone()));
        if let Some(effect) = effect {
            edit_layer(&a, |l| {
                l["effect"] = effect;
                fix_mod_target(l, info.as_ref());
            });
        }
    });
    let a = app.clone();
    g.on_set_blend(move |i| edit_layer(&a, |l| l["blend"] = json!(BLENDS[i as usize % BLENDS.len()])));
    let a = app.clone();
    g.on_set_mask(move |i| set_mask_kind(&a, i as usize));
    let a = app.clone();
    g.on_set_mask_check(move |id, on| {
        edit_layer(&a, |l| {
            let mut devices: Vec<Value> = l["mask"]["devices"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|d| d != id.as_str())
                .collect();
            if on {
                devices.push(json!(id.as_str()));
            }
            l["mask"]["devices"] = json!(devices);
        })
    });
    let a = app.clone();
    g.on_mask_key(move |vk| toggle_mask_key(&a, vk as u32));
    let a = app.clone();
    g.on_mask_hit(move |x, row| {
        if let Some(vk) = key_hit(x, row) {
            toggle_mask_key(&a, vk);
        }
    });
    let a = app.clone();
    g.on_mask_board_key(move |text, repeat| {
        if repeat {
            return true;
        }
        let Some(vk) = vk_from_text(&text) else {
            return false;
        };
        if !with_view(|v| layout(v).iter().any(|k| k.0 == vk)) {
            return false;
        }
        toggle_mask_key(&a, vk);
        true
    });
    let a = app.clone();
    g.on_clear_mask_keys(move || edit_layer(&a, |l| l["mask"]["keys"] = json!([])));
    let a = app.clone();
    g.on_set_mod(move |i| set_mod_source(&a, i as usize));
    let a = app.clone();
    g.on_delete_custom(move |name| {
        report(commands::delete_custom_effect(a.clone(), shared(&a), name.to_string()));
    });
    let a = app.clone();
    g.on_set_opacity(move |v| {
        clear_bad_of("layer:opacity");
        edit_layer(&a, |l| l["opacity"] = json!(v / 100.0));
    });
    let a = app.clone();
    g.on_opacity_typed(move |text| {
        let label = tr(&a, "Opacity");
        if let Some(v) = check_number(&a, "layer", "layer:opacity", &label, &text, 0.0, 100.0, 0) {
            edit_layer(&a, |l| l["opacity"] = json!(v / 100.0));
        }
        redraw(&a);
    });
    let a = app.clone();
    g.on_set_scope(move |i| edit_layer(&a, |l| l["scope"] = json!(SCOPES[i as usize % 3])));
    let a = app.clone();
    g.on_set_check(move |id, on| {
        edit_layer(&a, |l| {
            let mut devices: Vec<Value> = l["devices"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter(|d| d != id.as_str())
                .collect();
            if on {
                devices.push(json!(id.as_str()));
            }
            l["devices"] = json!(devices);
        })
    });
    let a = app.clone();
    g.on_set_when(move |i| {
        edit_layer(&a, |l| {
            let kinds = offered(&WHENS, l["when"].as_str().unwrap_or("always"));
            l["when"] = json!(kinds[i as usize % kinds.len()].0);
        })
    });
    let a = app.clone();
    g.on_set_battery(move |i| {
        if let Some(key) = ed(|e| e.layer_battery_keys.get(i as usize).cloned()) {
            edit_layer(&a, |l| l["battery"] = json!(key));
        }
    });
    let a = app.clone();
    g.on_set_low(move |v| {
        clear_bad_of("layer:low");
        edit_layer(&a, |l| l["low"] = json!(v));
    });
    let a = app.clone();
    g.on_low_typed(move |text| {
        let label = tr(&a, "Low at");
        if let Some(v) = check_number(&a, "layer", "layer:low", &label, &text, 1.0, 100.0, 0) {
            edit_layer(&a, |l| l["low"] = json!(v));
        }
        redraw(&a);
    });
    let a = app.clone();
    g.on_app_typed(move |t| {
        ed(|e| e.app_typed = t.to_string());
        let stale = ed(|e| e.app_asked.is_none_or(|t| t.elapsed() > Duration::from_secs(3)));
        if stale {
            ed(|e| e.app_asked = Some(Instant::now()));
            let a2 = a.clone();
            std::thread::Builder::new().name("foxden-app-list".into()).spawn(move || {
                let names = crate::apps::list_apps();
                let _ = slint::invoke_from_event_loop(move || {
                    ed(|e| e.app_list = names);
                    redraw(&a2);
                });
            }).expect("thread start");
        }
        redraw(&a);
    });
    let a = app.clone();
    g.on_add_app(move |name| {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        edit_layer(&a, |l| {
            let apps = l["apps"].as_array().cloned().unwrap_or_default();
            if !apps.iter().any(|x| app_name(x.as_str().unwrap_or("")) == app_name(&name)) {
                let mut apps = apps;
                apps.push(json!(name));
                l["apps"] = json!(apps);
            }
        });
    });
    let a = app.clone();
    g.on_remove_app(move |n| {
        edit_layer(&a, |l| {
            if let Some(apps) = l["apps"].as_array_mut()
                && (n as usize) < apps.len()
            {
                apps.remove(n as usize);
            }
        })
    });
    let a = app.clone();
    g.on_reset_layer(move || {
        let default = with_view(|v| {
            let sel = ed(|e| e.sel);
            layer_info(v, &v.snap["layers"][sel as usize]["effect"]).0.map(|i| i["default"].clone())
        });
        if let Some(d) = default {
            edit_layer(&a, |l| l["effect"] = d);
        }
    });
    let a = app.clone();
    g.on_copy_layer(move || {
        let i = ed(|e| e.sel);
        if i < 0 {
            return;
        }
        edit_layers(&a, |l| {
            if let Some(layer) = l.get(i as usize).cloned() {
                l.insert(i as usize + 1, layer);
            }
        });
        focus_layer(&a, i + 1);
    });
    let a = app.clone();
    g.on_remove_layer(move || {
        let i = ed(|e| e.sel);
        if i < 0 {
            return;
        }
        edit_layers(&a, |l| {
            if (i as usize) < l.len() {
                l.remove(i as usize);
                follow_move(l, i as usize, None);
            }
        });
        let len = with_view(|v| layers_len(v));
        focus_layer(&a, i.min(len - 1));
    });

    let a = app.clone();
    g.on_open_picker(move |pid| open_picker(&a, &pid));
    let a = app.clone();
    g.on_picker_set(move |n, v| {
        ed(|e| {
            e.hsv[n as usize % 3] = v;
            e.picker_bad = -1;
            e.picker_problem.clear();
        });
        let rgb = ed(|e| from_hsv(e.hsv));
        choose(&a, rgb, true);
    });
    let a = app.clone();
    g.on_picker_typed(move |n, text| {
        let (name, max) = [("Hue", 360.0), ("Saturation", 100.0), ("Brightness", 100.0)][n as usize % 3];
        match text.trim().parse::<f32>().ok().filter(|v| (0.0..=max).contains(&v.round())) {
            Some(v) => {
                ed(|e| {
                    e.hsv[n as usize % 3] = v.round();
                    e.picker_bad = -1;
                    e.picker_problem.clear();
                });
                let rgb = ed(|e| from_hsv(e.hsv));
                choose(&a, rgb, true);
            }
            None => {
                let what = tr(&a, name);
                let line = tr(&a, &format!("{what} must be from 0 to {max}."));
                ed(|e| {
                    e.picker_bad = n;
                    e.picker_problem = line;
                });
                redraw(&a);
            }
        }
    });
    let a = app.clone();
    g.on_picker_hex(move |text| match from_hex(&text) {
        Some(rgb) => {
            ed(|e| {
                e.picker_bad = -1;
                e.picker_problem.clear();
            });
            choose(&a, rgb, false);
        }
        None => {
            let line = tr(&a, "Enter a colour as six hex digits, such as #FF6A00.");
            ed(|e| {
                e.picker_bad = 3;
                e.picker_problem = line;
            });
            redraw(&a);
        }
    });
    let a = app.clone();
    g.on_picker_tile(move |hex| {
        if let Some(rgb) = from_hex(&hex) {
            choose(&a, rgb, false);
        }
    });
    let a = app.clone();
    g.on_picker_escape(move || {
        ed(|e| {
            e.picker_bad = -1;
            e.picker_problem.clear();
        });
        redraw(&a);
    });

    let a = app.clone();
    g.on_stop_temp(move |i, text| {
        let (max, level) = ed(|e| (e.stops_max, e.stops_level));
        let v = text.trim().parse::<f64>().ok().filter(|v| v.is_finite() && (0.0..=max).contains(v));
        match v {
            Some(v) => {
                ed(|e| {
                    e.stops_bad = -1;
                    e.stops_problem.clear();
                });
                edit_stops(&a, |stops| {
                    if let Some(s) = stops.get_mut(i as usize) {
                        s["temp"] = json!(v);
                    }
                });
            }
            None => {
                let line = tr(&a, if level { "Enter a level from 0 to 100%." } else { "Enter a temperature from 0 to 150 °C." });
                ed(|e| {
                    e.stops_bad = i;
                    e.stops_problem = line;
                });
                redraw(&a);
            }
        }
    });
    let a = app.clone();
    g.on_add_stage(move || {
        close_picker();
        edit_stops(&a, |stops| {
            if stops.len() >= MAX_STAGES {
                return;
            }
            let last = stops
                .iter()
                .max_by(|x, y| x["temp"].as_f64().unwrap_or(0.0).total_cmp(&y["temp"].as_f64().unwrap_or(0.0)))
                .cloned()
                .unwrap_or_else(|| json!({ "temp": 50.0, "color": [255, 0, 0] }));
            let temp = (last["temp"].as_f64().unwrap_or(50.0) + 10.0).min(ed(|e| e.stops_max));
            stops.push(json!({ "temp": temp, "color": last["color"] }));
        });
    });
    let a = app.clone();
    g.on_remove_stage(move |i| {
        close_picker();
        edit_stops(&a, |stops| {
            if stops.len() > 1 && (i as usize) < stops.len() {
                stops.remove(i as usize);
            }
        });
    });

    let a = app.clone();
    g.on_set_show_pad(move |on| {
        ed(|e| {
            e.show_pad = on;
            if !on && is_pad_key(e.cursor) {
                e.cursor = 0x41;
            }
        });
        redraw(&a);
    });
    let a = app.clone();
    g.on_key_toggle(move |vk| toggle_key(&a, vk as u32));
    let a = app.clone();
    g.on_board_key(move |text, repeat| {
        if repeat {
            return true;
        }
        let Some(vk) = vk_from_text(&text) else {
            return false;
        };
        if !with_view(|v| layout(v).iter().any(|k| k.0 == vk)) {
            return false;
        }
        toggle_key(&a, vk);
        true
    });
    let a = app.clone();
    g.on_clear_keys(move || edit_layer(&a, |l| l["effect"]["keys"] = json!([])));
    let a = app.clone();
    g.on_board_hit(move |x, row, erase, start| board_hit(&a, x, row, erase, start));
    let a = app.clone();
    g.on_paint_key(move |text| paint_key(&a, &text));
    let a = app.clone();
    g.on_paint_tool(move |erase| {
        ed(|e| e.erase = erase);
        redraw(&a);
    });
    let a = app.clone();
    g.on_paint_recent_pick(move |hex| {
        if let Some(rgb) = from_hex(&hex) {
            ed(|e| {
                e.brush = rgb;
                e.erase = false;
            });
            redraw(&a);
        }
    });
    let a = app.clone();
    g.on_paint_group(move |i| {
        let vks: Vec<u32> = match KEY_GROUPS.get(i as usize) {
            Some(Some(group)) => group.to_vec(),
            _ => with_view(|v| layout(v).iter().map(|k| k.0).collect()),
        };
        paint(&a, &vks, false);
        remember_brush();
        redraw(&a);
    });
    let a = app.clone();
    g.on_fill_empty(move || {
        let vks: Vec<u32> = with_view(|v| layout(v).iter().map(|k| k.0).collect());
        let empty: Vec<u32> = ed(|e| vks.into_iter().filter(|vk| !e.painting.contains_key(vk)).collect());
        let brush = ed(|e| e.brush);
        set_keys(&a, &empty, Some(brush));
    });
    let a = app.clone();
    g.on_clear_paint(move || {
        let vks: Vec<u32> = with_view(|v| layout(v).iter().map(|k| k.0).collect());
        set_keys(&a, &vks, None);
    });
    let a = app.clone();
    g.on_use_map(move |i| {
        let m = with_view(|v| v.snap["key_maps"].get(i as usize).cloned());
        if let Some(m) = m {
            use_map(&a, &m);
            let line = tr(&a, &format!("Using {}.", s(&m["name"])));
            say(&a, line);
        }
    });
    let a = app.clone();
    g.on_map_named(move |t| {
        ed(|e| e.map_name = t.to_string());
        redraw(&a);
    });
    let a = app.clone();
    g.on_save_map(move |name| {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        let m = current_map(&name);
        match serde_json::from_value(m.clone()) {
            Ok(km) => match key_maps::save_key_map(a.clone(), shared(&a), km) {
                Ok(()) => {
                    ed(|e| e.paint_name = name.clone());
                    let line = tr(&a, &format!("Saved {name}."));
                    say(&a, line);
                }
                Err(err) => say(&a, sentence(&err)),
            },
            Err(err) => say(&a, sentence(&err.to_string())),
        }
    });
    let a = app.clone();
    g.on_delete_map(move |name| {
        let name = ed(|e| if name.trim().is_empty() { e.paint_name.clone() } else { name.trim().to_string() });
        let known = with_view(|v| saved_names(v).contains(&name));
        if !known {
            let line = tr(&a, "Pick a saved key map first.");
            return say(&a, line);
        }
        match key_maps::delete_key_map(a.clone(), shared(&a), name.clone()) {
            Ok(()) => {
                let line = tr(&a, &format!("Deleted {name}."));
                say(&a, line);
            }
            Err(err) => say(&a, sentence(&err)),
        }
    });
    let a = app.clone();
    g.on_copy_code(move |name| {
        let m = current_map(name.trim());
        match serde_json::from_value(m) {
            Ok(km) => {
                let code = key_maps::key_map_code(km);
                ed(|e| {
                    e.code = code;
                    e.copy_tick += 1;
                });
                let line = tr(&a, "Share code copied.");
                say(&a, line);
            }
            Err(err) => say(&a, sentence(&err.to_string())),
        }
    });
    let a = app.clone();
    g.on_add_code(move |code| {
        let result = key_maps::key_map_decode(code.trim().to_string()).and_then(|km| {
            let m = serde_json::to_value(&km).map_err(|e| e.to_string())?;
            key_maps::save_key_map(a.clone(), shared(&a), km)?;
            Ok(m)
        });
        match result {
            Ok(m) => {
                ed(|e| {
                    e.code.clear();
                    e.code_reset += 1;
                });
                use_map(&a, &m);
                let n = m["map"].as_array().map_or(0, Vec::len);
                let line = tr(&a, &format!("Added {}, {}.", s(&m["name"]), plural(n, "key")));
                say(&a, line);
            }
            Err(err) => say(&a, sentence(&err)),
        }
    });

    let a = app.clone();
    g.on_undo(move || step(&a, -1));
    let a = app.clone();
    g.on_redo(move || step(&a, 1));
}

pub fn event(w: &AppWindow, app: &AppHandle, view: &mut View, name: &str) {
    if name == "apps" || name == "fans" || name == "batteries" {
        apply(w, app, view);
    }
}

pub fn apply(w: &AppWindow, app: &AppHandle, view: &mut View) {
    let g = w.global::<EffectsPage>();
    ed(|e| {
        if view.snap["effect"]["kind"].is_string() {
            e.last_used.insert(key_of(&view.snap["effect"]), view.snap["effect"].clone());
        }
        track(e, &view.snap);
        let devices = view.snap["devices"].as_array().cloned().unwrap_or_default();
        let picked = view.canvas.selected.clone().filter(|id| devices.iter().any(|d| d["id"] == id.as_str()));
        let picked = picked.unwrap_or_default();
        let chosen = usize::try_from(e.sel).ok().and_then(|i| view.snap["layers"].get(i)).is_some_and(|l| l["scope"] == "chosen");
        if picked != e.device && !picked.is_empty() && chosen {
            // With a layer on chosen devices selected, a click on a device adds it to the layer or takes it out.
            view.canvas.selected = None;
            let (a, id, sel) = (app.clone(), picked.clone(), e.sel as usize);
            Timer::single_shot(Duration::ZERO, move || {
                edit_layers(&a, |l| {
                    if let Some(layer) = l.get_mut(sel) {
                        let mut list: Vec<Value> = layer["devices"].as_array().cloned().unwrap_or_default();
                        if list.iter().any(|x| x == id.as_str()) {
                            list.retain(|x| x != id.as_str());
                        } else {
                            list.push(json!(id));
                        }
                        layer["devices"] = json!(list);
                    }
                })
            });
        } else if picked != e.device {
            if !picked.is_empty() {
                e.sel = -1;
                e.picker.clear();
            }
            e.device = picked;
        }
        let cover = usize::try_from(e.sel).map(|i| cover_ids(view, i)).unwrap_or_default();
        if e.hovering < 0 && view.canvas.cover != cover {
            view.canvas.cover = cover;
            super::stage::redraw(w, view);
        }
        let len = layers_len(view);
        if e.sel >= len {
            e.sel = len - 1;
        }
        render_layers(&g, app, view, e);
        render_devices(&g, app, view, e);
        g.set_layer_sel(e.sel);
        g.set_bad(e.bad.clone().into());
        if e.sel < 0 {
            render_base(&g, app, view, e);
        } else {
            render_layer(&g, app, view, e);
        }
        render_picker(&g, app, view, e);
        fill(g.get_recent(), recent_tiles(e, e.rgb), |m| g.set_recent(m));
        g.set_can_undo(e.hist.at > 0 && (e.hist.at as usize) < e.hist.steps.len());
        g.set_can_redo(((e.hist.at + 1) as usize) < e.hist.steps.len());
        g.set_focus_tick(e.focus_tick);
    });
}

// ---- Reading the snapshot

fn layers_len(v: &View) -> i32 {
    v.snap["layers"].as_array().map_or(0, Vec::len) as i32
}

/// The background being edited: the main one, or the chosen device's own.
fn edited(v: &View) -> Value {
    let device = ed(|e| e.device.clone());
    match v.snap["overrides"].get(&device) {
        Some(o) if !device.is_empty() && !o.is_null() => o.clone(),
        _ => v.effect.clone(),
    }
}

fn edited_in(v: &View, e: &Ed) -> Value {
    match v.snap["overrides"].get(&e.device) {
        Some(o) if !e.device.is_empty() && !o.is_null() => o.clone(),
        _ => v.effect.clone(),
    }
}

/// What tells catalogue entries apart: the kind, or `custom:<name>` for an effect written in the effect language.
fn key_of(effect: &Value) -> String {
    match effect["kind"].as_str().unwrap_or_default() {
        "custom" => format!("custom:{}", effect["name"].as_str().unwrap_or_default()),
        kind => kind.to_string(),
    }
}

fn is_custom(entry: &Value) -> bool {
    entry["custom"].as_bool().unwrap_or(false)
}

/// A catalogue entry's label; custom effects carry the user's own text.
fn label_of(app: &AppHandle, entry: &Value) -> String {
    let label = entry["label"].as_str().unwrap_or_default();
    if is_custom(entry) { label.to_string() } else { tr(app, label) }
}

/// A name for an effect the catalogue does not have.
fn bare_name(effect: &Value) -> String {
    match effect["kind"].as_str().unwrap_or_default() {
        "custom" => effect["name"].as_str().unwrap_or_default().to_string(),
        kind => words(kind),
    }
}

/// The error of a broken custom effect.
fn custom_error(v: &View, effect: &Value) -> Option<String> {
    if effect["kind"] != "custom" {
        return None;
    }
    let list = v.snap["custom_effects"].as_array()?;
    let found = list.iter().find(|c| c["name"] == effect["name"])?;
    found["error"].as_str().filter(|e| !e.is_empty()).map(str::to_string)
}

fn find_entry(v: &View, post: bool, key: &str) -> Option<Value> {
    let list = if post { "post_catalog" } else { "catalog" };
    v.snap[list].as_array()?.iter().find(|c| key_of(&c["default"]) == key).cloned()
}

/// A layer effect's catalogue entry, and whether it is a key or overlay effect.
fn layer_info(v: &View, effect: &Value) -> (Option<Value>, bool) {
    let key = key_of(effect);
    match find_entry(v, true, &key) {
        Some(post) => (Some(post), true),
        None => (find_entry(v, false, &key), false),
    }
}

fn layer_name(app: &AppHandle, v: &View, layer: &Value) -> String {
    layer_info(v, &layer["effect"]).0.map_or_else(|| bare_name(&layer["effect"]), |i| label_of(app, &i))
}

/// The catalogue entry behind "effect" (the background being edited) or "layer" (the selected layer).
fn entry(v: &View, target: &str) -> Option<Value> {
    if target == "layer" {
        let sel = ed(|e| e.sel);
        return layer_info(v, &v.snap["layers"][sel.max(0) as usize]["effect"]).0;
    }
    find_entry(v, false, &key_of(&edited(v)))
}

/// Every effect a layer can draw, under headings, with labels ready to show.
fn layer_kinds(app: &AppHandle, v: &View) -> (Vec<GroupOption>, Vec<Option<(bool, String)>>) {
    let mut options = Vec::new();
    let mut kinds = Vec::new();
    let groups = [
        ("Key and overlay effects", "post_catalog", true, false),
        ("Effects", "catalog", false, false),
        ("Custom effects", "catalog", false, true),
    ];
    for (title, list, post, custom) in groups {
        let entries: Vec<&Value> = v.snap[list]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| is_custom(c) == custom && c["default"]["kind"] != "none")
            .collect();
        if custom && entries.is_empty() {
            continue;
        }
        options.push((tr(app, title), true));
        kinds.push(None);
        for c in entries {
            options.push((label_of(app, c), false));
            kinds.push(Some((post, key_of(&c["default"]))));
        }
    }
    let options = options
        .into_iter()
        .map(|(label, header)| GroupOption { label: label.into(), header })
        .collect();
    (options, kinds)
}

fn layout(v: &View) -> Vec<(u32, f32, i32, f32)> {
    v.snap["key_layout"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| {
            (
                k["vk"].as_u64().unwrap_or(0) as u32,
                k["x"].as_f64().unwrap_or(0.0) as f32,
                k["row"].as_i64().unwrap_or(0) as i32,
                k["w"].as_f64().unwrap_or(1.0) as f32,
            )
        })
        .collect()
}

fn is_pad_key(vk: u32) -> bool {
    with_view(|v| layout(v).iter().any(|k| k.0 == vk && on_pad(k.1)))
}

fn saved_names(v: &View) -> Vec<String> {
    v.snap["key_maps"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| m["name"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn apps_seen(v: &View) -> (Vec<String>, Option<String>) {
    let apps = v.events.get("apps").cloned().unwrap_or(Value::Null);
    let running = apps["running"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| a.as_str().map(str::to_string))
        .collect();
    (running, apps["front"].as_str().map(str::to_string))
}

/// Wireless devices' batteries, lowest first.
fn batteries(v: &View) -> Vec<Value> {
    match v.events.get("batteries") {
        Some(Value::Array(list)) => list.clone(),
        _ => serde_json::to_value(crate::battery::get_batteries())
            .ok()
            .and_then(|l| l.as_array().cloned())
            .unwrap_or_default(),
    }
}

fn battery_now(list: &[Value], chosen: &str) -> Option<Value> {
    let mut read = list.iter().filter(|b| b["percent"].is_u64());
    if chosen.is_empty() {
        read.min_by_key(|b| b["percent"].as_u64()).cloned()
    } else {
        read.find(|b| b["key"] == chosen).cloned()
    }
}

/// The first choice stands for the lowest or any battery; a chosen device that is gone stays listed.
fn battery_options(v: &View, first: &str, chosen: &str) -> (Vec<GroupOption>, Vec<String>, i32) {
    let mut options: Vec<(String, String)> = vec![(String::new(), first.to_string())];
    for b in batteries(v) {
        options.push((b["key"].as_str().unwrap_or_default().into(), b["name"].as_str().unwrap_or_default().into()));
    }
    if !options.iter().any(|(k, _)| k == chosen) {
        options.push((chosen.to_string(), chosen.to_string()));
    }
    let index = options.iter().position(|(k, _)| k == chosen).unwrap_or(0) as i32;
    let keys = options.iter().map(|(k, _)| k.clone()).collect();
    let options = options.into_iter().map(|(_, n)| GroupOption { label: n.into(), header: false }).collect();
    (options, keys, index)
}

/// What a battery choice reads now; `none_lowest` and `none_device` say there is no reading.
fn battery_status(app: &AppHandle, v: &View, chosen: &str, none_lowest: &str, none_device: &str) -> String {
    if !v.snap["settings"]["battery_tray"].as_bool().unwrap_or(true) {
        return tr(app, "Turn on Batteries in Settings to read battery levels.");
    }
    match battery_now(&batteries(v), chosen) {
        None => {
            let none = if chosen.is_empty() { none_lowest } else { none_device };
            if none.is_empty() { String::new() } else { tr(app, none) }
        }
        Some(b) => {
            let (name, pct) = (b["name"].as_str().unwrap_or_default(), b["percent"].as_u64().unwrap_or(0));
            let charging = if b["charging"].as_bool().unwrap_or(false) { ", charging" } else { "" };
            if chosen.is_empty() {
                tr(app, &format!("Lowest is {name} at {pct}%{charging}"))
            } else {
                tr(app, &format!("Now {pct}%{charging}"))
            }
        }
    }
}

/// Temperature sensors, without power readings.
fn sensors(v: &View) -> Vec<Value> {
    let fans = v.events.get("fans").cloned().unwrap_or(Value::Null);
    fans["sensors"].as_array().into_iter().flatten().filter(|s| s["kind"] != "power").cloned().collect()
}

/// Options, ids and index of a sensor choice, and what it reads now; `missing` says there is no reading.
fn sensor_choice(app: &AppHandle, v: &View, chosen: &str, missing: &str) -> (Vec<GroupOption>, Vec<String>, i32, String) {
    let service = v.events.get("fans").and_then(|f| f["service"].as_str()).unwrap_or_default().to_string();
    let sensors = sensors(v);
    let mut options: Vec<(String, String)> =
        sensors.iter().map(|s| (s["id"].as_str().unwrap_or("").into(), s["name"].as_str().unwrap_or("").into())).collect();
    if !options.iter().any(|(id, _)| id == chosen) {
        let name = if chosen.is_empty() { tr(app, "None") } else { chosen.to_string() };
        options.push((chosen.to_string(), name));
    }
    let index = options.iter().position(|(id, _)| id == chosen).unwrap_or(0) as i32;
    let ids = options.iter().map(|(id, _)| id.clone()).collect();
    let options = options.into_iter().map(|(_, n)| GroupOption { label: n.into(), header: false }).collect();
    let sensor = sensors.iter().find(|s| s["id"] == chosen);
    let status = if !v.snap["settings"]["fans_module"].as_bool().unwrap_or(true) {
        tr(app, "Turn on the Fans module to read temperatures.")
    } else if !service.is_empty() && service != "running" {
        tr(app, "Start the service in the Fans tab to read temperatures.")
    } else if !service.is_empty() && sensor.is_none_or(|s| s["value"].is_null()) {
        tr(app, missing)
    } else if let Some(s) = sensor {
        tr(app, &format!("Now {:.1} °C", s["value"].as_f64().unwrap_or(0.0)))
    } else {
        String::new()
    };
    (options, ids, index, status)
}

fn app_name(name: &str) -> String {
    let n = name.trim().to_lowercase();
    n.strip_suffix(".exe").map(str::to_string).unwrap_or(n)
}

/// Whether a layer tied to apps shows right now.
fn live(v: &View, layer: &Value) -> bool {
    let (running, front) = apps_seen(v);
    let named = |n: &str| layer["apps"].as_array().into_iter().flatten().any(|a| app_name(a.as_str().unwrap_or("")) == n);
    if layer["when"] == "battery_low" {
        let key = layer["battery"].as_str().unwrap_or_default();
        let low = layer["low"].as_f64().unwrap_or(20.0);
        return batteries(v).iter().any(|b| {
            (key.is_empty() || b["key"] == key)
                && b["percent"].as_f64().is_some_and(|p| p <= low)
                && !b["charging"].as_bool().unwrap_or(false)
        });
    }
    match layer["when"].as_str() {
        Some("running") => running.iter().any(|r| named(r)),
        Some("front") => front.is_some_and(|f| named(&f)),
        _ => true,
    }
}

// ---- Writing

/// Sends the background being edited: the device's own when one is chosen.
fn set_edited(app: &AppHandle, effect: Value) {
    let device = ed(|e| e.device.clone());
    with_view(|v| {
        if device.is_empty() {
            v.effect = effect.clone();
            v.snap["effect"] = effect.clone();
        } else if let Some(o) = v.snap["overrides"].as_object_mut() {
            o.insert(device.clone(), effect.clone());
        } else {
            v.snap["overrides"] = json!({ device.clone(): effect.clone() });
        }
    });
    match serde_json::from_value(effect) {
        Ok(effect) if device.is_empty() => report(commands::set_effect(app.clone(), shared(app), effect)),
        Ok(effect) => report(commands::set_override(app.clone(), shared(app), device, Some(effect))),
        Err(e) => report(Err(e.to_string())),
    }
    redraw(app);
}

fn edit_layers(app: &AppHandle, change: impl FnOnce(&mut Vec<Value>)) {
    let layers = with_view(|v| {
        let mut layers = v.snap["layers"].as_array().cloned().unwrap_or_default();
        change(&mut layers);
        v.snap["layers"] = json!(layers);
        v.snap["layers"].clone()
    });
    match serde_json::from_value(layers) {
        Ok(layers) => report(commands::set_layers(app.clone(), shared(app), layers)),
        Err(e) => report(Err(e.to_string())),
    }
    redraw(app);
}

fn edit_layer(app: &AppHandle, change: impl FnOnce(&mut Value)) {
    let sel = ed(|e| e.sel);
    if sel < 0 {
        return;
    }
    edit_layers(app, |l| {
        if let Some(layer) = l.get_mut(sel as usize) {
            change(layer);
        }
    });
}

fn set_param(app: &AppHandle, target: &str, name: &str, value: Value) {
    match target {
        "layer" => edit_layer(app, |l| l["effect"][name] = value),
        "mask" => edit_layer(app, |l| set_mask_field(l, name, value)),
        "mod" => edit_layer(app, |l| set_mod_field(l, name, value)),
        _ => {
            let mut effect = with_view(|v| edited(v));
            effect[name] = value;
            set_edited(app, effect);
        }
    }
}

/// Commits a text parameter, or marks it when it is too long.
fn set_text(app: &AppHandle, target: &str, name: &str, text: &str) {
    let Some((p, custom)) = with_view(|v| {
        let e = entry(v, target)?;
        Some((e["params"].as_array()?.iter().find(|p| p["name"] == name).cloned()?, is_custom(&e)))
    }) else {
        return;
    };
    let max = p["control"]["max"].as_u64().unwrap_or(u64::MAX) as usize;
    let id = format!("{target}:{name}");
    if text.chars().count() > max {
        let label = p["label"].as_str().unwrap_or(name);
        let what = if custom { label.to_string() } else { tr(app, label) };
        let line = tr(app, &format!("{what} can be up to {max} characters."));
        ed(|e| {
            e.bad = id;
            e.problem = (target.to_string(), line);
        });
        return redraw(app);
    }
    clear_bad_of(&id);
    set_param(app, target, name, json!(text));
}

fn set_mask_kind(app: &AppHandle, i: usize) {
    let kind = MASKS[i % MASKS.len()];
    edit_layer(app, |l| {
        if l["mask"]["kind"] == kind {
            return;
        }
        l["mask"] = match kind {
            "region" => json!({ "kind": "region", "rect": [0.0, 0.0, 0.5, 1.0], "feather": 0.05 }),
            "gradient" => json!({ "kind": "gradient", "angle": 0.0, "from": 0.0, "to": 1.0 }),
            "keys" => json!({ "kind": "keys", "keys": [] }),
            "devices" => json!({ "kind": "devices", "devices": [] }),
            _ => json!({ "kind": "none" }),
        };
    });
}

fn set_mask_field(l: &mut Value, name: &str, value: Value) {
    if name == "invert" {
        l["mask_invert"] = value;
        return;
    }
    if !l["mask"].is_object() {
        return;
    }
    match ["x", "y", "w", "h"].iter().position(|n| *n == name) {
        Some(i) => {
            if l["mask"]["rect"].as_array().is_none_or(|r| r.len() != 4) {
                l["mask"]["rect"] = json!([0.0, 0.0, 1.0, 1.0]);
            }
            l["mask"]["rect"][i] = value;
        }
        None => l["mask"][name] = value,
    }
}

/// Writes a modulation slider, from the units shown to the ones stored.
fn set_mod_field(l: &mut Value, name: &str, value: Value) {
    let m = &mut l["modulation"];
    if !m.is_object() {
        return;
    }
    let n = value.as_f64().unwrap_or(0.0);
    match name {
        "band" => m["source"]["band"] = json!((n.round() - 1.0).clamp(0.0, 15.0) as u64),
        "low" | "high" => m["source"][name] = value,
        "min" | "max" if m["target"] == "opacity" => m[name] = json!(round_to(n / 100.0, 2)),
        _ => m[name] = value,
    }
}

/// The choices this system has, and the one in use.
fn offered(all: &[(&'static str, &'static str)], now: &str) -> Vec<(&'static str, &'static str)> {
    all.iter().copied().filter(|(kind, _)| *kind == now || crate::supports::input(kind)).collect()
}

/// Options and index of a choice from `offered`.
fn choice(app: &AppHandle, kinds: &[(&str, &str)], now: &str) -> (Vec<GroupOption>, i32) {
    let options = kinds.iter().map(|(_, label)| GroupOption { label: tr(app, label).into(), header: false }).collect();
    (options, kinds.iter().position(|(kind, _)| *kind == now).unwrap_or(0) as i32)
}

fn set_mod_source(app: &AppHandle, i: usize) {
    let (sel, len) = (ed(|e| e.sel), with_view(|v| layers_len(v)));
    let now = with_view(|v| v.snap["layers"][sel.max(0) as usize]["modulation"]["source"]["kind"].as_str().map(str::to_string));
    let kinds = offered(&SOURCES, now.as_deref().unwrap_or_default());
    let kind = kinds[i % kinds.len()].0;
    let sensor = with_view(|v| sensors(v).first().and_then(|s| s["id"].as_str()).unwrap_or_default().to_string());
    edit_layer(app, |l| {
        if kind.is_empty() {
            l["modulation"] = Value::Null;
            return;
        }
        if l["modulation"]["source"]["kind"] == kind {
            return;
        }
        let below = if sel > 0 { sel - 1 } else if len > 1 { 1 } else { 0 };
        let source = match kind {
            "band" => json!({ "kind": "band", "band": 0 }),
            "sensor" => json!({ "kind": "sensor", "sensor": sensor, "low": 30.0, "high": 80.0 }),
            "layer" => json!({ "kind": "layer", "index": below }),
            "battery" => json!({ "kind": "battery", "device": "" }),
            k => json!({ "kind": k }),
        };
        if l["modulation"].is_object() {
            l["modulation"]["source"] = source;
        } else {
            l["modulation"] = json!({ "source": source, "target": "opacity", "min": 0.0, "max": 1.0, "smooth": 0.1 });
        }
    });
}

fn mod_choice(app: &AppHandle, name: &str, i: usize) {
    let (sensor, battery, layer, target) = ed(|e| {
        (e.mod_sensor_ids.get(i).cloned(), e.mod_battery_keys.get(i).cloned(), e.mod_layers.get(i).copied().flatten(), e.mod_targets.get(i).cloned())
    });
    let (field, value) = match name {
        "sensor" => ("sensor", sensor.map(|s| json!(s))),
        "device" => ("device", battery.map(|b| json!(b))),
        "layer" => ("index", layer.map(|i| json!(i))),
        "target" => {
            let Some(target) = target else {
                return;
            };
            let range = with_view(|v| {
                let layer = v.snap["layers"].get(ed(|e| e.sel).max(0) as usize).cloned().unwrap_or_default();
                target_range(v, &layer, &target)
            });
            let (lo, hi, _, scale) = range;
            return edit_layer(app, |l| {
                let m = &mut l["modulation"];
                if m.is_object() && m["target"] != target.as_str() {
                    m["target"] = json!(target);
                    m["min"] = json!(lo / scale);
                    m["max"] = json!(hi / scale);
                }
            });
        }
        _ => return,
    };
    if let Some(value) = value {
        edit_layer(app, |l| {
            if l["modulation"].is_object() {
                l["modulation"]["source"][field] = value;
            }
        });
    }
}

/// Points a modulation back at the opacity when the layer's new effect lacks what it changed.
fn fix_mod_target(l: &mut Value, info: Option<&Value>) {
    let m = &mut l["modulation"];
    let target = m["target"].as_str().unwrap_or("opacity");
    if !m.is_object() || target == "opacity" {
        return;
    }
    let kept = info
        .and_then(|i| i["params"].as_array())
        .is_some_and(|ps| ps.iter().any(|p| p["name"] == target && p["control"]["type"] == "range"));
    if !kept {
        m["target"] = json!("opacity");
        m["min"] = json!(0.0);
        m["max"] = json!(1.0);
    }
}

fn choose_effect(app: &AppHandle, kind: &str) {
    let effect = ed(|e| e.last_used.get(kind).cloned())
        .or_else(|| with_view(|v| find_entry(v, false, kind).map(|e| e["default"].clone())));
    if let Some(effect) = effect {
        set_edited(app, effect);
    }
}

fn search_key(app: &AppHandle, key: &str) -> String {
    let (rows, found) = with_view(|v| {
        let q = ed(|e| e.search.trim().to_lowercase());
        let rows = ed(|e| e.shown.clone());
        let found: Vec<String> = rows
            .iter()
            .filter(|k| find_entry(v, false, k).is_some_and(|c| label_of(app, &c).to_lowercase().contains(&q)))
            .cloned()
            .collect();
        (rows, found)
    });
    let kind = with_view(|v| key_of(&edited(v)));
    let used = (key == "down").then(|| found.iter().find(|k| **k == kind).cloned()).flatten();
    let Some(row) = used.or_else(|| found.first().cloned()).or_else(|| rows.first().cloned()) else {
        return String::new();
    };
    choose_effect(app, &row);
    row
}

fn select_layer(app: &AppHandle, i: i32) {
    let len = with_view(|v| layers_len(v));
    if i < -1 || i >= len {
        return;
    }
    focus_layer(app, i);
}

/// Selects a layer, or the background with -1, and moves the focus to its row.
fn focus_layer(app: &AppHandle, i: i32) {
    let len = with_view(|v| {
        v.canvas.selected = None;
        layers_len(v)
    });
    ed(|e| {
        if e.sel != i {
            e.picker.clear();
            e.bad.clear();
            e.problem = Default::default();
        }
        e.sel = i;
        e.focus_tick += 1;
    });
    with_win(|w| w.global::<EffectsPage>().set_focus_row(if i < 0 { -1 } else { len - 1 - i }));
    redraw(app);
}

fn move_layer(app: &AppHandle, from: i32, to: i32) {
    let n = with_view(|v| layers_len(v));
    let to = to.clamp(0, n - 1);
    if from == to || from < 0 || from >= n {
        return;
    }
    edit_layers(app, |l| {
        let layer = l.remove(from as usize);
        l.insert(to as usize, layer);
        follow_move(l, from as usize, Some(to as usize));
    });
    focus_layer(app, to);
}

/// Keeps layers driven by another layer pointing at the same one after a move or removal.
fn follow_move(layers: &mut [Value], from: usize, to: Option<usize>) {
    for l in layers {
        let source = &l["modulation"]["source"];
        if source["kind"] != "layer" {
            continue;
        }
        let i = source["index"].as_u64().unwrap_or(0) as usize;
        match foxden_core::moved(i, from, to) {
            Some(i) => l["modulation"]["source"]["index"] = json!(i),
            None => l["modulation"] = Value::Null,
        }
    }
}

fn add_layer(app: &AppHandle, i: i32) {
    let Some(Some((post, kind))) = ed(|e| e.add_kinds.get(i as usize).cloned()) else {
        return;
    };
    let Some(effect) = with_view(|v| find_entry(v, post, &kind).map(|e| e["default"].clone())) else {
        return;
    };
    let keyboards = kind.starts_with("press_") || kind == "key_lights" || kind == "key_colours";
    let layer = json!({
        "enabled": true, "opacity": 1.0, "blend": "normal",
        "scope": if keyboards { "keyboards" } else { "all" },
        "devices": [], "when": "always", "apps": [], "battery": "", "low": 20,
        "mask": { "kind": "none" }, "mask_invert": false, "modulation": null, "effect": effect,
    });
    edit_layers(app, |l| l.push(layer));
    let len = with_view(|v| layers_len(v));
    focus_layer(app, len - 1);
}

// ---- Exact numbers and the problem line

fn clear_bad_of(id: &str) {
    ed(|e| {
        if e.bad == id {
            e.bad.clear();
            e.problem = Default::default();
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn check_number(app: &AppHandle, target: &str, id: &str, what: &str, text: &str, min: f64, max: f64, digits: usize) -> Option<f64> {
    let value = text.trim().parse::<f64>().ok().map(|v| round_to(v, digits));
    match value.filter(|v| *v >= min && *v <= max) {
        Some(v) => {
            clear_bad_of(id);
            Some(v)
        }
        None => {
            let line = tr(app, &format!("{what} must be from {} to {}.", num(min), num(max)));
            ed(|e| {
                e.bad = id.to_string();
                e.problem = (target.to_string(), line);
            });
            None
        }
    }
}

fn range_text(app: &AppHandle, target: &str, name: &str, text: &str) {
    let Some((what, min, max, step)) = with_view(|v| range_spec(app, v, target, name)) else {
        return;
    };
    if let Some(v) = check_number(app, target, &format!("{target}:{name}"), &what, text, min, max, digits(step)) {
        set_param(app, target, name, json!(v));
    }
    redraw(app);
}

/// The label, bounds and step of a slider, as shown.
fn range_spec(app: &AppHandle, v: &View, target: &str, name: &str) -> Option<(String, f64, f64, f64)> {
    if target == "mask" || target == "mod" {
        let layer = v.snap["layers"].get(ed(|e| e.sel).max(0) as usize)?;
        let specs = if target == "mask" { mask_specs(app, &layer["mask"]) } else { mod_specs(app, v, layer) };
        return specs.into_iter().find(|s| s.name == name).map(|s| (s.label, s.min, s.max, s.step));
    }
    let e = entry(v, target)?;
    let p = e["params"].as_array()?.iter().find(|p| p["name"] == name)?;
    let c = &p["control"];
    let label = p["label"].as_str().unwrap_or(name);
    Some((
        if is_custom(&e) { label.to_string() } else { tr(app, label) },
        c["min"].as_f64().unwrap_or(0.0),
        c["max"].as_f64().unwrap_or(1.0),
        c["step"].as_f64().unwrap_or(0.01),
    ))
}

fn round_to(v: f64, digits: usize) -> f64 {
    let f = 10f64.powi(digits as i32);
    (v * f).round() / f
}

fn digits(step: f64) -> usize {
    // Steps arrive as f32 widened to f64, so 0.01 reads 0.009999999776; print them back at f32 precision.
    let text = format!("{}", step as f32);
    text.split('.').nth(1).map_or(0, str::len)
}

fn num(v: f64) -> String {
    let t = format!("{v}");
    t.strip_suffix(".0").map(str::to_string).unwrap_or(t)
}

// ---- Rendering

fn plural(n: usize, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

fn sentence(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn words(t: &str) -> String {
    sentence(t).replace('_', " ")
}

fn scope_words(app: &AppHandle, v: &View, layer: &Value) -> String {
    match layer["scope"].as_str() {
        Some("chosen") => {
            let chosen = layer["devices"].as_array().cloned().unwrap_or_default();
            let devices = v.snap["devices"].as_array().cloned().unwrap_or_default();
            let there: Vec<&Value> = devices.iter().filter(|d| chosen.contains(&d["id"])).collect();
            if there.len() == 1 {
                there[0]["name"].as_str().unwrap_or_default().to_string()
            } else {
                tr(app, &plural(there.len(), "device"))
            }
        }
        Some("keyboards") => tr(app, "Keyboards"),
        _ => tr(app, "All devices"),
    }
}

fn when_words(app: &AppHandle, v: &View, layer: &Value) -> String {
    if layer["when"] == "battery_low" {
        let low = num(layer["low"].as_f64().unwrap_or(20.0));
        let key = layer["battery"].as_str().unwrap_or_default();
        if key.is_empty() {
            return tr(app, &format!("while any battery is at {low}% or less"));
        }
        let list = batteries(v);
        let name = list.iter().find(|b| b["key"] == key).and_then(|b| b["name"].as_str()).unwrap_or(key);
        return tr(app, &format!("while {name} is at {low}% or less"));
    }
    let apps: Vec<&str> = layer["apps"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    match layer["when"].as_str() {
        Some("always") | None => String::new(),
        _ if apps.is_empty() => tr(app, "no app yet"),
        Some(when) => {
            let more = if apps.len() > 1 { format!(" +{}", apps.len() - 1) } else { String::new() };
            let names = format!("{}{more}", apps[0]);
            if when == "front" {
                tr(app, &format!("{names} in front"))
            } else {
                tr(app, &format!("while {names} is open"))
            }
        }
    }
}

/// Whether a layer's scope takes in a device, before its exclude list.
fn reaches(layer: &Value, d: &Value) -> bool {
    match layer["scope"].as_str() {
        Some("keyboards") => d["kind"] == "keyboard",
        Some("chosen") => layer["devices"].as_array().is_some_and(|l| l.contains(&d["id"])),
        _ => true,
    }
}

fn excluded(layer: &Value, id: &str) -> bool {
    layer["exclude"].as_array().is_some_and(|l| l.iter().any(|x| x == id))
}

fn device_state(v: &View, d: &Value) -> &'static str {
    let id = d["id"].as_str().unwrap_or_default();
    if !d["enabled"].as_bool().unwrap_or(true) {
        "off"
    } else if super::devices::own_effect(d) {
        "hw"
    } else if v.snap["overrides"].get(id).is_some_and(|o| !o.is_null()) {
        "own"
    } else {
        "follow"
    }
}

/// Devices the layer at `i` draws on now.
fn cover_ids(v: &View, i: usize) -> Vec<String> {
    let Some(layer) = v.snap["layers"].get(i) else {
        return Vec::new();
    };
    if !layer["enabled"].as_bool().unwrap_or(true) {
        return Vec::new();
    }
    v.snap["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| matches!(device_state(v, d), "follow" | "own"))
        .filter(|d| reaches(layer, d) && !excluded(layer, d["id"].as_str().unwrap_or_default()))
        .filter_map(|d| d["id"].as_str().map(String::from))
        .collect()
}

fn render_devices(g: &EffectsPage, app: &AppHandle, v: &View, e: &mut Ed) {
    let devices = v.snap["devices"].as_array().cloned().unwrap_or_default();
    let label = |st: &str| match st {
        "off" => tr(app, "Off"),
        "hw" => tr(app, "Hardware"),
        "own" => tr(app, "Own"),
        _ => tr(app, "Follows"),
    };
    let rows: Vec<LightDev> = devices
        .iter()
        .map(|d| {
            let st = device_state(v, d);
            let lit = matches!(st, "follow" | "own");
            LightDev {
                id: s(&d["id"]),
                name: s(&d["name"]),
                state: st.into(),
                chip: label(st).into(),
                level: if lit { format!("{}%", (d["brightness"].as_f64().unwrap_or(1.0) * 100.0).round()) } else { "–".into() }
                    .into(),
                selected: d["id"] == e.device.as_str(),
            }
        })
        .collect();
    fill(g.get_devs(), rows, |m| g.set_devs(m));
    g.set_dev_id(e.device.clone().into());
    let Some(d) = devices.iter().find(|d| d["id"] == e.device.as_str()) else {
        fill(g.get_dev_layers(), Vec::new(), |m| g.set_dev_layers(m));
        return;
    };
    let st = device_state(v, d);
    let leds = d["leds"].as_array().map_or(0, Vec::len);
    let kind = d["kind"].as_str().unwrap_or("other");
    let kind = match kind {
        "gpu" => "Graphics card".to_string(),
        "strip" => "Light strip".to_string(),
        k => sentence(&k.replace('_', " ")),
    };
    g.set_dev_name(s(&d["name"]));
    g.set_dev_kind(format!("{} · {}", tr(app, &kind), tr(app, &plural(leds, "LED"))).into());
    g.set_dev_state(st.into());
    g.set_dev_brightness(d["brightness"].as_f64().unwrap_or(1.0) as f32);
    g.set_dev_hw(d["hardware"]["modes"].as_array().is_some_and(|m| !m.is_empty()));
    let base = find_entry(v, false, &key_of(&v.snap["effect"]))
        .map_or_else(|| bare_name(&v.snap["effect"]), |c| label_of(app, &c));
    let note = match st {
        "follow" => tr(app, &format!("Uses the background, {base}. Pick Own to give it an effect of its own.")),
        "hw" => tr(app, "Runs its own onboard effect. FoxDen layers don't reach it."),
        "off" => tr(app, "Set to black, then FoxDen stops writing to it."),
        _ => String::new(),
    };
    g.set_dev_note(note.into());
    let under = if st == "own" { tr(app, "Under them: its own effect") } else { tr(app, &format!("Under them: the background, {base}")) };
    g.set_dev_base(under.into());
    let layers = v.snap["layers"].as_array().cloned().unwrap_or_default();
    let id = e.device.as_str();
    let rows: Vec<DevLayer> = layers
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, l)| reaches(l, d))
        .map(|(i, l)| DevLayer {
            index: i as i32,
            name: layer_name(app, v, l).into(),
            tag: if !l["enabled"].as_bool().unwrap_or(true) {
                tr(app, "hidden")
            } else if live(v, l) {
                tr(app, "on")
            } else {
                tr(app, "waiting")
            }
            .into(),
            on: !excluded(l, id),
        })
        .collect();
    fill(g.get_dev_layers(), rows, |m| g.set_dev_layers(m));
}

fn render_layers(g: &EffectsPage, app: &AppHandle, v: &View, e: &mut Ed) {
    let layers = v.snap["layers"].as_array().cloned().unwrap_or_default();
    let rows: Vec<LayerRow> = layers
        .iter()
        .rev()
        .map(|l| {
            let name = layer_name(app, v, l);
            let opacity = l["opacity"].as_f64().unwrap_or(1.0);
            let blend = l["blend"].as_str().unwrap_or("normal");
            let parts = [
                scope_words(app, v, l),
                when_words(app, v, l),
                if opacity < 1.0 { format!("{}%", (opacity * 100.0).round()) } else { String::new() },
                if blend != "normal" && blend != "over" { tr(app, &words(blend)) } else { String::new() },
            ];
            let enabled = l["enabled"].as_bool().unwrap_or(true);
            LayerRow {
                name: name.into(),
                tag: parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ").into(),
                enabled,
                waiting: enabled && !live(v, l),
            }
        })
        .collect();
    fill(g.get_layers(), rows, |m| g.set_layers(m));
    let own = v.snap["overrides"].as_object().map_or(0, |o| o.values().filter(|x| !x.is_null()).count());
    let base = find_entry(v, false, &key_of(&v.snap["effect"]))
        .map_or_else(|| bare_name(&v.snap["effect"]), |c| label_of(app, &c));
    let tag = if own > 0 { format!("{base} · {}", tr(app, &format!("{own} own"))) } else { base };
    g.set_base_tag(tag.into());

    let (options, kinds) = layer_kinds(app, v);
    let mut add = vec![GroupOption { label: tr(app, "Add a layer").into(), header: false }];
    add.extend(options);
    let mut add_kinds = vec![None];
    add_kinds.extend(kinds);
    e.add_kinds = add_kinds;
    fill(g.get_add_options(), add, |m| g.set_add_options(m));
}

const CATEGORIES: [&str; 5] = ["Simple", "Moving", "Particles", "Live", "Custom"];

/// Where an effect sits in the picker.
fn category(key: &str) -> usize {
    match key {
        "none" | "static" | "breathing" | "cycle" | "gradient" | "color_shift" | "heartbeat" | "strobe" | "checker"
        | "daylight" => 0,
        "snowfall" | "rain" | "embers" | "fireflies" | "meteors" | "bubbles" | "sparkle" | "starfield" | "matrix"
        | "clouds" | "aurora" | "lava_lamp" => 2,
        "audio_spectrum" | "audio_pulse" | "screen_ambience" | "temperature" | "sensor" | "stages" | "battery"
        | "device" => 3,
        k if k.starts_with("custom") => 4,
        _ => 1,
    }
}

fn render_base(g: &EffectsPage, app: &AppHandle, v: &View, e: &mut Ed) {
    let effect = edited_in(v, e);
    let kind = key_of(&effect);
    let overrides = &v.snap["overrides"];
    let has_own = |id: &str| overrides.get(id).is_some_and(|o| !o.is_null());
    let devices: Vec<Value> = v.snap["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["enabled"].as_bool().unwrap_or(true))
        .cloned()
        .collect();
    let mut options = vec![GroupOption { label: tr(app, "All devices").into(), header: false }];
    let names: Vec<&str> = devices.iter().map(|d| d["name"].as_str().unwrap_or_default()).collect();
    for (i, d) in devices.iter().enumerate() {
        let name = numbered(&names, i);
        let label = if has_own(d["id"].as_str().unwrap_or("")) { tr(app, &format!("{name} (own)")) } else { name.to_string() };
        options.push(GroupOption { label: label.into(), header: false });
    }
    e.device_ids = devices.iter().map(|d| d["id"].as_str().unwrap_or_default().to_string()).collect();
    fill(g.get_edit_options(), options, |m| g.set_edit_options(m));
    let index = e.device_ids.iter().position(|id| *id == e.device).map_or(0, |i| i + 1);
    g.set_edit_index(index as i32);
    let own = !e.device.is_empty() && has_own(&e.device);
    g.set_follow(!e.device.is_empty() && !own);
    g.set_own(own);

    let q = e.search.trim().to_lowercase();
    let mut shown = Vec::new();
    let mut matches = 0;
    let picks: Vec<(usize, EffectPick, String)> = v.snap["catalog"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let k = key_of(&c["default"]);
            let label = label_of(app, c);
            let hit = label.to_lowercase().contains(&q);
            if hit {
                matches += 1;
            }
            if !hit && k != kind {
                return None;
            }
            let pick =
                EffectPick { kind: k.as_str().into(), label: label.into(), tag: !hit, custom: is_custom(c), header: false };
            Some((category(&k), pick, k))
        })
        .collect();
    let mut picks = picks;
    picks.sort_by_key(|p| p.0);
    let mut rows = Vec::new();
    let mut last = usize::MAX;
    for (cat, pick, k) in picks {
        if cat != last {
            last = cat;
            let label = tr(app, CATEGORIES[cat]);
            rows.push(EffectPick { kind: "".into(), label: label.into(), tag: false, custom: false, header: true });
        }
        rows.push(pick);
        shown.push(k);
    }
    let picks = rows;
    g.set_effect_at(picks.iter().position(|p| !p.header && p.kind.as_str() == kind).map_or(-1, |i| i as i32));
    e.shown = shown;
    fill(g.get_effects(), picks, |m| g.set_effects(m));
    g.set_no_match(matches == 0);
    g.set_effect_kind(kind.clone().into());
    let info = find_entry(v, false, &kind);
    g.set_effect_label(info.as_ref().map(|c| label_of(app, c)).unwrap_or_default().into());
    if g.get_search().as_str() != e.search {
        g.set_search(e.search.clone().into());
    }
    let customs: Vec<CustomRow> = v.snap["custom_effects"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let name = c["name"].as_str().unwrap_or_default();
            let label = c["label"].as_str().filter(|l| !l.is_empty()).unwrap_or(name);
            CustomRow { name: name.into(), label: label.into(), error: s(&c["error"]) }
        })
        .collect();
    fill(g.get_customs(), customs, |m| g.set_customs(m));

    let rows = param_rows(app, v, e, info.as_ref(), &effect, "effect");
    let old = g.get_params();
    fill(old.clone(), keep_options(&old, rows), |m| g.set_params(m));
    g.set_params_problem(problem_line(v, e, "effect", &effect).into());
}

/// A typed value that was refused, or else the error of a broken custom effect.
fn problem_line(v: &View, e: &Ed, slot: &str, effect: &Value) -> String {
    if e.problem.0 == slot {
        return e.problem.1.clone();
    }
    if slot == "mask" || slot == "mod" {
        return String::new();
    }
    custom_error(v, effect).unwrap_or_default()
}

fn render_layer(g: &EffectsPage, app: &AppHandle, v: &View, e: &mut Ed) {
    let layer = v.snap["layers"][e.sel as usize].clone();
    let (info, _) = layer_info(v, &layer["effect"]);
    let kind = key_of(&layer["effect"]);
    e.last_layer.insert(kind.clone(), layer["effect"].clone());
    let title = info.as_ref().map_or_else(|| tr(app, "Layer"), |i| label_of(app, i));
    g.set_layer_title(title.into());

    let (options, kinds) = layer_kinds(app, v);
    let post = find_entry(v, true, &kind).is_some();
    let index = kinds.iter().position(|k| k.as_ref().is_some_and(|(p, k)| *p == post && *k == kind));
    fill(g.get_kind_options(), options, |m| g.set_kind_options(m));
    g.set_kind_index(index.unwrap_or(0) as i32);
    let blend = layer["blend"].as_str().unwrap_or("normal");
    g.set_blend_index(BLENDS.iter().position(|b| *b == blend).unwrap_or(0) as i32);
    let opacity = (layer["opacity"].as_f64().unwrap_or(1.0) * 100.0).round();
    g.set_opacity(opacity as f32);
    g.set_opacity_text(num(opacity).into());
    let scope = layer["scope"].as_str().unwrap_or("all");
    g.set_scope_index(SCOPES.iter().position(|x| *x == scope).unwrap_or(0) as i32);
    let chosen = layer["devices"].as_array().cloned().unwrap_or_default();
    let checks: Vec<CheckRow> = v.snap["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| CheckRow { id: s(&d["id"]), name: s(&d["name"]), on: chosen.contains(&d["id"]) })
        .collect();
    fill(g.get_checks(), checks, |m| g.set_checks(m));
    let when = layer["when"].as_str().unwrap_or("always");
    let (options, index) = choice(app, &offered(&WHENS, when), when);
    fill(g.get_when_options(), options, |m| g.set_when_options(m));
    g.set_when_index(index);
    g.set_when_kind(when.into());
    let key = layer["battery"].as_str().unwrap_or_default();
    let low = layer["low"].as_f64().unwrap_or(20.0);
    let (options, keys, index) = battery_options(v, &tr(app, "Any device"), key);
    e.layer_battery_keys = keys;
    fill(g.get_battery_options(), options, |m| g.set_battery_options(m));
    g.set_battery_index(index);
    g.set_low(low as f32);
    g.set_low_text(num(low).into());
    let hint = if !v.snap["settings"]["battery_tray"].as_bool().unwrap_or(true) {
        tr(app, "Turn on Batteries in Settings to read battery levels.")
    } else if !key.is_empty() && battery_now(&batteries(v), key).is_none() {
        tr(app, "No reading from this device. The layer stays hidden.")
    } else if key.is_empty() {
        tr(app, &format!("Shows while any device is at {}% or less and not charging.", num(low)))
    } else {
        tr(app, &format!("Shows while this device is at {}% or less and not charging.", num(low)))
    };
    g.set_battery_hint(hint.into());
    let apps: Vec<SharedString> = layer["apps"].as_array().into_iter().flatten().map(s).collect();
    let typed = e.app_typed.trim().to_lowercase();
    let choices: Vec<SharedString> = e
        .app_list
        .iter()
        .filter(|n| n.to_lowercase().contains(&typed) && !apps.iter().any(|a| app_name(a) == app_name(n)))
        .take(8)
        .map(|n| n.as_str().into())
        .collect();
    fill(g.get_app_choices(), choices, |m| g.set_app_choices(m));
    let hint = if !apps.is_empty() {
        if cfg!(windows) {
            tr(app, "Pick an app with a window open, or type its .exe name.")
        } else {
            tr(app, "Pick an open app, or type its name.")
        }
    } else {
        let until = if when == "front" { "in front." } else { "open." };
        tr(app, "Add an app. The layer stays hidden until one is {0}").replace("{0}", &tr(app, until))
    };
    g.set_app_hint(hint.into());
    fill(g.get_apps(), apps, |m| g.set_apps(m));

    let mut rows = param_rows(app, v, e, info.as_ref(), &layer["effect"], "layer");
    // The second colour only matters when the colours fade to it.
    let colors = layer["effect"]["colors"].as_str();
    rows.retain(|p| match p.name.as_str() {
        "second" => colors == Some("fade_to_second"),
        "color" => colors.is_none_or(|c| c == "single" || c == "fade_to_second"),
        _ => true,
    });
    let old = g.get_layer_params();
    fill(old.clone(), keep_options(&old, rows), |m| g.set_layer_params(m));
    g.set_layer_problem(problem_line(v, e, "layer", &layer["effect"]).into());
    render_keys(g, app, v, e, &layer);
    render_mask(g, app, v, e, &layer);
    render_mod(g, app, v, e, &layer, info.as_ref());
}

fn render_mask(g: &EffectsPage, app: &AppHandle, v: &View, e: &mut Ed, layer: &Value) {
    let mask = &layer["mask"];
    let kind = mask["kind"].as_str().unwrap_or("none");
    g.set_mask_index(MASKS.iter().position(|m| *m == kind).unwrap_or(0) as i32);
    g.set_mask_invert(layer["mask_invert"].as_bool().unwrap_or(false));
    let leds = if kind == "leds" {
        let id = mask["device"].as_str().unwrap_or_default();
        let devices = v.snap["devices"].as_array().cloned().unwrap_or_default();
        let name = devices.iter().find(|d| d["id"] == id).and_then(|d| d["name"].as_str()).unwrap_or(id);
        tr(app, &format!("Some LEDs of {name}"))
    } else {
        String::new()
    };
    g.set_mask_leds(leds.into());
    let rows: Vec<EParam> = mask_specs(app, mask).iter().map(spec_row).collect();
    fill(g.get_mask_params(), rows, |m| g.set_mask_params(m));
    let chosen = mask["devices"].as_array().cloned().unwrap_or_default();
    let checks: Vec<CheckRow> = v.snap["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|d| CheckRow { id: s(&d["id"]), name: s(&d["name"]), on: chosen.contains(&d["id"]) })
        .collect();
    fill(g.get_mask_checks(), checks, |m| g.set_mask_checks(m));
    if kind == "keys" {
        let on: Vec<u32> = mask["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_u64()).map(|k| k as u32).collect();
        let (caps, count) = key_caps(app, v, e, &on, [232, 130, 46]);
        fill(g.get_mask_keys(), caps, |m| g.set_mask_keys(m));
        g.set_mask_key_count(count.into());
        g.set_show_pad(e.show_pad);
    }
    g.set_mask_problem(problem_line(v, e, "mask", layer).into());
}

fn render_mod(g: &EffectsPage, app: &AppHandle, v: &View, e: &mut Ed, layer: &Value, info: Option<&Value>) {
    let m = &layer["modulation"];
    let src = &m["source"];
    let kind = if m.is_object() { src["kind"].as_str().unwrap_or_default() } else { "" };
    let (options, index) = choice(app, &offered(&SOURCES, kind), kind);
    fill(g.get_mod_options(), options, |m| g.set_mod_options(m));
    g.set_mod_index(index);
    let mut rows = Vec::new();
    if m.is_object() {
        let specs = mod_specs(app, v, layer);
        let take = |name: &str| specs.iter().find(|s| s.name == name).map(spec_row);
        match kind {
            "band" => rows.extend(take("band")),
            "sensor" => {
                let (options, ids, index, status) =
                    sensor_choice(app, v, src["sensor"].as_str().unwrap_or_default(), "No reading from this sensor.");
                e.mod_sensor_ids = ids;
                rows.push(choice_row("sensor", tr(app, "Sensor"), "sensor", options, index, status));
                rows.extend(take("low"));
                rows.extend(take("high"));
            }
            "layer" => {
                let at = src["index"].as_u64().map(|i| i as usize);
                let mut options: Vec<(String, Option<usize>)> = v.snap["layers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .enumerate()
                    .filter(|(i, _)| *i as i32 != e.sel)
                    .map(|(i, l)| (layer_name(app, v, l), Some(i)))
                    .collect();
                if !options.iter().any(|(_, i)| *i == at) {
                    options.push((tr(app, "None"), at));
                }
                let index = options.iter().position(|(_, i)| *i == at).unwrap_or(0) as i32;
                e.mod_layers = options.iter().map(|(_, i)| *i).collect();
                let options = options.into_iter().map(|(n, _)| GroupOption { label: n.into(), header: false }).collect();
                rows.push(choice_row("layer", tr(app, "Layer"), "choice", options, index, String::new()));
            }
            "battery" => {
                let chosen = src["device"].as_str().unwrap_or_default();
                let (options, keys, index) = battery_options(v, &tr(app, "Lowest battery"), chosen);
                e.mod_battery_keys = keys;
                let status = battery_status(app, v, chosen, "", "");
                rows.push(choice_row("device", tr(app, "Device"), "battery", options, index, status));
            }
            _ => {}
        }
        let target = m["target"].as_str().unwrap_or("opacity");
        let custom = info.is_some_and(is_custom);
        let mut targets = vec![("opacity".to_string(), tr(app, "Opacity"))];
        for p in info.and_then(|i| i["params"].as_array()).into_iter().flatten() {
            let name = p["name"].as_str().unwrap_or_default();
            if p["control"]["type"] == "range" && name != "speed" {
                let label = p["label"].as_str().unwrap_or(name);
                targets.push((name.to_string(), if custom { label.to_string() } else { tr(app, label) }));
            }
        }
        if !targets.iter().any(|(n, _)| n == target) {
            targets.push((target.to_string(), words(target)));
        }
        let index = targets.iter().position(|(n, _)| n == target).unwrap_or(0) as i32;
        e.mod_targets = targets.iter().map(|(n, _)| n.clone()).collect();
        let options = targets.into_iter().map(|(_, l)| GroupOption { label: l.into(), header: false }).collect();
        rows.push(choice_row("target", tr(app, "Changes"), "choice", options, index, String::new()));
        rows.extend(take("min"));
        rows.extend(take("max"));
        rows.extend(take("smooth"));
    }
    let old = g.get_mod_params();
    fill(old.clone(), keep_options(&old, rows), |m| g.set_mod_params(m));
    g.set_mod_problem(problem_line(v, e, "mod", layer).into());
}

fn choice_row(name: &str, label: String, control: &str, options: Vec<GroupOption>, index: i32, status: String) -> EParam {
    EParam {
        name: name.into(),
        label: label.into(),
        control: control.into(),
        options: ModelRc::new(VecModel::from(options)),
        index,
        status: status.into(),
        ..Default::default()
    }
}

/// One slider of the mask or modulation, in the units shown.
struct Spec {
    name: &'static str,
    label: String,
    min: f64,
    max: f64,
    step: f64,
    value: f64,
}

fn spec(name: &'static str, label: String, (min, max, step): (f64, f64, f64), value: f64) -> Spec {
    Spec { name, label, min, max, step, value }
}

fn spec_row(sp: &Spec) -> EParam {
    EParam {
        name: sp.name.into(),
        label: sp.label.clone().into(),
        control: "range".into(),
        min: sp.min as f32,
        max: sp.max as f32,
        step: sp.step as f32,
        value: sp.value as f32,
        text: format!("{:.*}", digits(sp.step), sp.value).into(),
        ..Default::default()
    }
}

fn mask_specs(app: &AppHandle, mask: &Value) -> Vec<Spec> {
    let f = |k: &str| mask[k].as_f64().unwrap_or(0.0);
    let unit = (0.0, 1.0, 0.01);
    match mask["kind"].as_str() {
        Some("region") => {
            let r = |i: usize| mask["rect"][i].as_f64().unwrap_or(0.0);
            vec![
                spec("x", tr(app, "Left"), unit, r(0)),
                spec("y", tr(app, "Top"), unit, r(1)),
                spec("w", tr(app, "Width"), unit, r(2)),
                spec("h", tr(app, "Height"), unit, r(3)),
                spec("feather", tr(app, "Feather"), (0.0, 0.3, 0.01), f("feather")),
            ]
        }
        Some("gradient") => vec![
            spec("angle", tr(app, "Angle"), (0.0, 360.0, 1.0), f("angle")),
            spec("from", tr(app, "Hidden at"), (-0.5, 1.5, 0.01), f("from")),
            spec("to", tr(app, "Shown at"), (-0.5, 1.5, 0.01), f("to")),
        ],
        _ => Vec::new(),
    }
}

/// The shown range of what a modulation changes, and how many shown units make one stored unit.
fn target_range(v: &View, layer: &Value, target: &str) -> (f64, f64, f64, f64) {
    if target == "opacity" {
        return (0.0, 100.0, 1.0, 100.0);
    }
    let info = layer_info(v, &layer["effect"]).0;
    let param = info
        .as_ref()
        .and_then(|i| i["params"].as_array())
        .and_then(|ps| ps.iter().find(|p| p["name"] == target && p["control"]["type"] == "range"));
    match param {
        Some(p) => {
            let c = &p["control"];
            (c["min"].as_f64().unwrap_or(0.0), c["max"].as_f64().unwrap_or(1.0), c["step"].as_f64().unwrap_or(0.01), 1.0)
        }
        None => (0.0, 1.0, 0.01, 1.0),
    }
}

fn mod_specs(app: &AppHandle, v: &View, layer: &Value) -> Vec<Spec> {
    let m = &layer["modulation"];
    if !m.is_object() {
        return Vec::new();
    }
    let src = &m["source"];
    let mut out = Vec::new();
    match src["kind"].as_str() {
        Some("band") => out.push(spec("band", tr(app, "Band"), (1.0, 16.0, 1.0), src["band"].as_f64().unwrap_or(0.0) + 1.0)),
        Some("sensor") => {
            out.push(spec("low", tr(app, "Low °C"), (0.0, 150.0, 1.0), src["low"].as_f64().unwrap_or(30.0)));
            out.push(spec("high", tr(app, "High °C"), (0.0, 150.0, 1.0), src["high"].as_f64().unwrap_or(80.0)));
        }
        _ => {}
    }
    let (lo, hi, step, scale) = target_range(v, layer, m["target"].as_str().unwrap_or("opacity"));
    let shown = |k: &str| round_to(m[k].as_f64().unwrap_or(0.0) * scale, digits(step));
    out.push(spec("min", tr(app, "From"), (lo, hi, step), shown("min")));
    out.push(spec("max", tr(app, "To"), (lo, hi, step), shown("max")));
    out.push(spec("smooth", tr(app, "Smoothing"), (0.0, 2.0, 0.05), m["smooth"].as_f64().unwrap_or(0.0)));
    out
}

/// Reuses the option lists of rows that did not change, so that open lists stay open.
fn keep_options(old: &ModelRc<EParam>, mut rows: Vec<EParam>) -> Vec<EParam> {
    for (i, row) in rows.iter_mut().enumerate() {
        if let Some(prev) = old.row_data(i)
            && prev.options.row_count() == row.options.row_count()
            && prev.options.iter().zip(row.options.iter()).all(|(a, b)| a == b)
        {
            row.options = prev.options.clone();
        }
    }
    rows
}

fn param_rows(app: &AppHandle, v: &View, e: &mut Ed, info: Option<&Value>, effect: &Value, target: &str) -> Vec<EParam> {
    let mut rows = Vec::new();
    let custom = info.is_some_and(is_custom);
    let say = |t: &str| if custom { t.to_string() } else { tr(app, t) };
    for p in info.and_then(|i| i["params"].as_array()).into_iter().flatten() {
        let name = p["name"].as_str().unwrap_or_default();
        let value = &effect[name];
        let c = &p["control"];
        let mut row = EParam {
            name: name.into(),
            label: say(p["label"].as_str().unwrap_or("")).into(),
            control: s(&c["type"]),
            ..Default::default()
        };
        match c["type"].as_str().unwrap_or_default() {
            "range" => {
                let step = c["step"].as_f64().unwrap_or(0.01);
                row.min = c["min"].as_f64().unwrap_or(0.0) as f32;
                row.max = c["max"].as_f64().unwrap_or(1.0) as f32;
                row.step = step as f32;
                let v = value.as_f64().unwrap_or(0.0);
                row.value = v as f32;
                row.text = format!("{:.*}", digits(step), v).into();
            }
            "color" => {
                let rgb = rgb_of(value);
                row.color = slint_color(rgb);
                row.hex = to_hex(rgb).into();
            }
            "toggle" => row.on = value.as_bool().unwrap_or(false),
            "text" => {
                row.text = s(value);
                row.max = c["max"].as_f64().unwrap_or(0.0) as f32;
            }
            "choice" => {
                let options: Vec<GroupOption> = c["options"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|o| {
                        let o = o.as_str().unwrap_or("");
                        GroupOption { label: if custom { o.into() } else { tr(app, &words(o)).into() }, header: false }
                    })
                    .collect();
                row.index = c["options"]
                    .as_array()
                    .and_then(|o| o.iter().position(|o| o == value))
                    .unwrap_or(0) as i32;
                row.options = ModelRc::new(VecModel::from(options));
            }
            "sensor" => {
                let chosen = value.as_str().unwrap_or_default();
                let (options, ids, index, status) =
                    sensor_choice(app, v, chosen, "No reading from this sensor. The coldest stage is shown.");
                e.sensor_ids = ids;
                row.index = index;
                row.options = ModelRc::new(VecModel::from(options));
                row.status = status.into();
            }
            "battery" => {
                let chosen = value.as_str().unwrap_or_default();
                let (options, keys, index) = battery_options(v, &tr(app, "Lowest battery"), chosen);
                e.battery_keys = keys;
                row.index = index;
                row.options = ModelRc::new(VecModel::from(options));
                let status = battery_status(
                    app,
                    v,
                    chosen,
                    "No battery readings yet. The lowest stage is shown.",
                    "No reading from this device. The lowest stage is shown.",
                );
                row.status = status.into();
            }
            "stops" => {
                e.stops_at = Some((target.to_string(), name.to_string()));
                e.stops_max = c["max"].as_f64().unwrap_or(150.0);
                e.stops_level = c["unit"] == "%";
                let level = e.stops_level;
                let stops: Vec<StopRow> = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|st| {
                        let rgb = rgb_of(&st["color"]);
                        StopRow { temp: num(st["temp"].as_f64().unwrap_or(0.0)).into(), color: slint_color(rgb), hex: to_hex(rgb).into() }
                    })
                    .collect();
                with_win(|w| {
                    let g = w.global::<EffectsPage>();
                    fill(g.get_stops(), stops, |m| g.set_stops(m));
                    g.set_stops_problem(e.stops_problem.clone().into());
                    g.set_stops_bad(e.stops_bad);
                    g.set_stops_level(level);
                });
            }
            _ => {}
        }
        rows.push(row);
    }
    rows
}

fn render_keys(g: &EffectsPage, app: &AppHandle, v: &View, e: &mut Ed, layer: &Value) {
    let effect = &layer["effect"];
    let keys_mode = effect.get("keys").is_some();
    let paint_mode = effect.get("map").is_some() && effect["kind"] == "key_colours";
    if !keys_mode && !paint_mode {
        return;
    }
    let lay = layout(v);
    let pad_of = |vk: u32| lay.iter().any(|k| k.0 == vk && on_pad(k.1));
    let mut caps = Vec::new();
    if keys_mode {
        let on: Vec<u32> = effect["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_u64()).map(|k| k as u32).collect();
        let (chosen, count) = key_caps(app, v, e, &on, rgb_of(&effect["color"]));
        caps = chosen;
        g.set_key_count(count.into());
    } else {
        let echo = e.stroke.is_none() && e.sent_at.is_none_or(|t| t.elapsed() > Duration::from_millis(400));
        if e.paint_layer != e.sel || echo {
            e.paint_layer = e.sel;
            e.painting = effect["map"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|p| Some((p[0].as_u64()? as u32, rgb_of(&p[1]))))
                .collect();
        }
        if e.painting.keys().any(|vk| pad_of(*vk)) {
            e.show_pad = true;
        }
        for k in &lay {
            let c = e.painting.get(&k.0).copied();
            let title = format!("{}, {}", key_name(k.0), c.map_or_else(|| tr(app, "not painted"), to_hex));
            caps.push(cap(k, title, c.is_some(), c.unwrap_or_default(), k.0 == e.cursor));
        }
        let colours: std::collections::BTreeSet<[u8; 3]> = e.painting.values().copied().collect();
        let count = if e.painting.is_empty() {
            tr(app, "No keys painted")
        } else {
            tr(app, &format!("{} in {}", plural(e.painting.len(), "key"), plural(colours.len(), "colour")))
        };
        g.set_key_count(count.into());
        g.set_brush(slint_color(e.brush));
        g.set_brush_hex(to_hex(e.brush).into());
        g.set_erasing(e.erase);
        fill(g.get_paint_recent(), recent_tiles(e, e.brush), |m| g.set_paint_recent(m));
        let names = saved_names(v);
        let first = if names.is_empty() { "No saved key maps" } else { "Use a saved key map" };
        let mut choices = vec![GroupOption { label: tr(app, first).into(), header: false }];
        choices.extend(names.iter().map(|n| GroupOption { label: n.as_str().into(), header: false }));
        fill(g.get_map_choices(), choices, |m| g.set_map_choices(m));
        let name = if e.map_name.trim().is_empty() { e.paint_name.clone() } else { e.map_name.trim().to_string() };
        g.set_can_delete_map(names.contains(&name));
        g.set_map_name(e.paint_name.clone().into());
        g.set_share_code(e.code.clone().into());
        g.set_copy_tick(e.copy_tick);
        g.set_code_reset(e.code_reset);
        g.set_paint_note(e.note.clone().into());
        let zoned: Vec<String> = v.snap["devices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| d["kind"] == "keyboard" && d["grid"][1].as_u64().is_some_and(|h| h <= 1))
            .map(|d| d["name"].as_str().unwrap_or_default().to_string())
            .collect();
        let zones = if zoned.is_empty() {
            String::new()
        } else {
            let lights = if zoned.len() == 1 { " lights" } else { " light" };
            tr(app, &format!("{}{lights} in zones, not single keys: each zone shows the colour most of its painted keys have.", zoned.join(", ")))
        };
        g.set_zones(zones.into());
    }
    fill(g.get_keys(), caps, |m| g.set_keys(m));
    g.set_show_pad(e.show_pad);
}

/// The board with the keys `on` lit in `rgb`, and a line naming them.
fn key_caps(app: &AppHandle, v: &View, e: &mut Ed, on: &[u32], rgb: [u8; 3]) -> (Vec<KeyCap>, String) {
    let lay = layout(v);
    if on.iter().any(|vk| lay.iter().any(|k| k.0 == *vk && on_pad(k.1))) {
        e.show_pad = true;
    }
    let caps = lay
        .iter()
        .map(|k| {
            let title = format!("{}{}", if on_pad(k.1) { tr(app, "Number pad") + " " } else { String::new() }, key_name(k.0));
            cap(k, title, on.contains(&k.0), rgb, false)
        })
        .collect();
    let count = if on.is_empty() {
        tr(app, "No keys chosen")
    } else {
        format!("{}: {}", tr(app, &plural(on.len(), "key")), on.iter().map(|vk| key_name(*vk)).collect::<Vec<_>>().join(" "))
    };
    (caps, count)
}

fn cap(k: &(u32, f32, i32, f32), title: String, on: bool, rgb: [u8; 3], cursor: bool) -> KeyCap {
    KeyCap {
        vk: k.0 as i32,
        x: k.1,
        w: k.3,
        row: k.2,
        label: key_short(k.0).into(),
        title: title.into(),
        pad: on_pad(k.1),
        on,
        fill: slint_color(rgb),
        ink: if contrast(rgb) { slint::Color::from_rgb_u8(0, 0, 0) } else { slint::Color::from_rgb_u8(255, 255, 255) },
        cursor,
    }
}

fn contrast([r, g, b]: [u8; 3]) -> bool {
    0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32 > 140.0
}

// ---- Colours

fn rgb_of(v: &Value) -> [u8; 3] {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

fn slint_color([r, g, b]: [u8; 3]) -> slint::Color {
    slint::Color::from_rgb_u8(r, g, b)
}

fn to_hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Three or six hex digits as a colour.
fn from_hex(text: &str) -> Option<[u8; 3]> {
    let t = text.trim().trim_start_matches('#');
    if !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let six: String = match t.len() {
        3 => t.chars().flat_map(|c| [c, c]).collect(),
        6 => t.to_string(),
        _ => return None,
    };
    let v = u32::from_str_radix(&six, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn to_hsv([r, g, b]: [u8; 3]) -> [f32; 3] {
    let (r, g, b) = (r as f32, g as f32, b as f32);
    let max = r.max(g).max(b);
    let span = max - r.min(g).min(b);
    let mut h = 0.0;
    if span > 0.0 {
        h = if max == r {
            (g - b) / span
        } else if max == g {
            (b - r) / span + 2.0
        } else {
            (r - g) / span + 4.0
        };
    }
    [(h * 60.0 + 360.0) % 360.0, if max > 0.0 { span / max * 100.0 } else { 0.0 }, max / 2.55]
}

fn from_hsv([h, s, v]: [f32; 3]) -> [u8; 3] {
    let part = |n: f32| {
        let k = (n + h / 60.0) % 6.0;
        (v * 2.55 * (1.0 - s / 100.0 * k.min(4.0 - k).clamp(0.0, 1.0))).round() as u8
    };
    [part(5.0), part(3.0), part(1.0)]
}

fn recent_tiles(e: &Ed, current: [u8; 3]) -> Vec<Tile> {
    e.recent.iter().map(|c| Tile { name: SharedString::new(), hex: to_hex(*c).into(), color: slint_color(*c), on: *c == current }).collect()
}

fn remember(e: &mut Ed, rgb: [u8; 3]) {
    let hex = to_hex(rgb);
    if PRESETS.iter().any(|(_, p)| *p == hex) {
        return;
    }
    e.recent.retain(|c| *c != rgb);
    e.recent.insert(0, rgb);
    e.recent.truncate(8);
}

fn remember_brush() {
    ed(|e| {
        if !e.erase {
            let b = e.brush;
            remember(e, b);
        }
    });
}

/// The colour a picker edits, read from the view.
fn picker_colour(v: &View, e: &Ed, pid: &str) -> Option<[u8; 3]> {
    if pid == "brush" {
        return Some(e.brush);
    }
    let (target, rest) = pid.split_once(':')?;
    let effect = if target == "layer" {
        v.snap["layers"].get(e.sel.max(0) as usize)?["effect"].clone()
    } else {
        edited_in(v, e)
    };
    if let Some(i) = rest.strip_prefix("stop:") {
        let (_, name) = e.stops_at.as_ref()?;
        let stop = effect[name.as_str()].get(i.parse::<usize>().ok()?)?;
        return Some(rgb_of(&stop["color"]));
    }
    effect.get(rest).map(rgb_of)
}

fn picker_key(v: &View, e: &Ed) -> String {
    let kind = if e.sel < 0 { key_of(&edited_in(v, e)) } else { key_of(&v.snap["layers"][e.sel as usize]["effect"]) };
    format!("{}|{}|{}", e.sel, e.device, kind)
}

fn open_picker(app: &AppHandle, pid: &str) {
    let open = ed(|e| e.picker == pid);
    close_picker();
    if !open {
        with_view(|v| {
            ed(|e| {
                if let Some(rgb) = picker_colour(v, e, pid) {
                    e.picker = pid.to_string();
                    e.picker_for = picker_key(v, e);
                    e.rgb = rgb;
                    e.before = rgb;
                    e.hsv = to_hsv(rgb);
                }
            })
        });
    }
    redraw(app);
}

fn close_picker() {
    ed(|e| {
        if !e.picker.is_empty() && e.rgb != e.before {
            let rgb = e.rgb;
            remember(e, rgb);
        }
        e.picker.clear();
        e.picker_bad = -1;
        e.picker_problem.clear();
    });
}

/// A colour chosen in the open picker, sent to what it edits.
fn choose(app: &AppHandle, rgb: [u8; 3], keep_hsv: bool) {
    let pid = ed(|e| {
        e.rgb = rgb;
        if !keep_hsv {
            e.hsv = to_hsv(rgb);
        }
        e.picker.clone()
    });
    if pid == "brush" {
        ed(|e| {
            e.brush = rgb;
            e.erase = false;
        });
        return redraw(app);
    }
    let Some((target, rest)) = pid.split_once(':') else {
        return;
    };
    match rest.strip_prefix("stop:").and_then(|i| i.parse::<usize>().ok()) {
        Some(i) => edit_stops(app, |stops| {
            if let Some(s) = stops.get_mut(i) {
                s["color"] = json!(rgb);
            }
        }),
        None => set_param(app, target, rest, json!(rgb)),
    }
}

fn render_picker(g: &EffectsPage, app: &AppHandle, v: &View, e: &mut Ed) {
    if !e.picker.is_empty() {
        let now = picker_colour(v, e, &e.picker.clone());
        match now {
            Some(rgb) if e.picker_for == picker_key(v, e) => {
                if rgb != e.rgb {
                    e.rgb = rgb;
                }
                if from_hsv(e.hsv) != e.rgb {
                    e.hsv = to_hsv(e.rgb);
                }
            }
            _ => {
                if e.rgb != e.before {
                    let rgb = e.rgb;
                    remember(e, rgb);
                }
                e.picker.clear();
            }
        }
    }
    g.set_picker(e.picker.clone().into());
    if e.picker.is_empty() {
        return;
    }
    let [h, s, val] = e.hsv;
    g.set_pick_h(h.round());
    g.set_pick_s(s.round());
    g.set_pick_v(val.round());
    if e.picker_bad != 0 {
        g.set_pick_ht(num(h.round() as f64).into());
    }
    if e.picker_bad != 1 {
        g.set_pick_st(num(s.round() as f64).into());
    }
    if e.picker_bad != 2 {
        g.set_pick_vt(num(val.round() as f64).into());
    }
    g.set_pick_hex(to_hex(e.rgb).into());
    let steps = |count: usize, at: &dyn Fn(f32) -> [f32; 3]| -> Vec<slint::Color> {
        (0..count).map(|i| slint_color(from_hsv(at((i as f32 + 0.5) / count as f32 * 100.0)))).collect()
    };
    fill(g.get_hue_track(), steps(12, &|k| [k * 3.6, 100.0, 100.0]), |m| g.set_hue_track(m));
    fill(g.get_sat_track(), steps(8, &|k| [h, k, val]), |m| g.set_sat_track(m));
    fill(g.get_val_track(), steps(8, &|k| [h, s, k]), |m| g.set_val_track(m));
    let presets: Vec<Tile> = PRESETS
        .iter()
        .map(|(name, hex)| {
            let rgb = from_hex(hex).unwrap_or_default();
            Tile { name: tr(app, name).into(), hex: (*hex).into(), color: slint_color(rgb), on: rgb == e.rgb }
        })
        .collect();
    fill(g.get_presets(), presets, |m| g.set_presets(m));
    g.set_picker_bad(e.picker_bad);
    g.set_picker_problem(e.picker_problem.clone().into());
}

// ---- Stages

fn edit_stops(app: &AppHandle, change: impl FnOnce(&mut Vec<Value>)) {
    let Some((target, name)) = ed(|e| e.stops_at.clone()) else {
        return;
    };
    let mut stops = with_view(|v| {
        let effect = if target == "layer" {
            v.snap["layers"][ed(|e| e.sel).max(0) as usize]["effect"].clone()
        } else {
            edited(v)
        };
        effect[name.as_str()].as_array().cloned().unwrap_or_default()
    });
    change(&mut stops);
    set_param(app, &target, &name, json!(stops));
}

// ---- Keyboards

fn toggle_key(app: &AppHandle, vk: u32) {
    edit_layer(app, |l| toggle_in(&mut l["effect"]["keys"], vk));
}

/// Adds or removes a key in a list of key codes.
fn toggle_in(list: &mut Value, vk: u32) {
    let mut keys: Vec<Value> = list.as_array().cloned().unwrap_or_default();
    match keys.iter().position(|k| k.as_u64() == Some(vk as u64)) {
        Some(i) => {
            keys.remove(i);
        }
        None => keys.push(json!(vk)),
    }
    *list = json!(keys);
}

/// Paints `vks` with `colour`, or clears them without one.
fn set_keys(app: &AppHandle, vks: &[u32], colour: Option<[u8; 3]>) {
    let changed = ed(|e| {
        let mut changed = false;
        for vk in vks {
            match colour {
                Some(c) if e.painting.get(vk) != Some(&c) => {
                    e.painting.insert(*vk, c);
                }
                None if e.painting.contains_key(vk) => {
                    e.painting.remove(vk);
                }
                _ => continue,
            }
            changed = true;
        }
        changed
    });
    if !changed {
        return redraw(app);
    }
    let map: Vec<Value> = ed(|e| {
        e.sent_at = Some(Instant::now());
        e.painting.iter().map(|(vk, c)| json!([vk, c])).collect()
    });
    edit_layer(app, |l| l["effect"]["map"] = json!(map));
}

fn paint(app: &AppHandle, vks: &[u32], erase: bool) {
    let colour = ed(|e| if erase || e.erase { None } else { Some(e.brush) });
    set_keys(app, vks, colour);
}

fn board_hit(app: &AppHandle, x: f32, row: i32, erase: bool, start: bool) {
    let paint_mode = with_view(|v| v.snap["layers"][ed(|e| e.sel).max(0) as usize]["effect"]["kind"] == "key_colours");
    if row < 0 {
        if ed(|e| e.stroke.take()) == Some(false) {
            remember_brush();
            redraw(app);
        }
        return;
    }
    let Some(vk) = key_hit(x, row) else {
        return;
    };
    if !paint_mode {
        if start {
            toggle_key(app, vk);
        }
        return;
    }
    if start {
        ed(|e| e.stroke = Some(erase || e.erase));
    }
    ed(|e| e.cursor = vk);
    paint(app, &[vk], erase);
}

/// The key under a point on the board.
fn key_hit(x: f32, row: i32) -> Option<u32> {
    let show_pad = ed(|e| e.show_pad);
    with_view(|v| {
        layout(v)
            .into_iter()
            .find(|k| k.2 == row && (x - k.1).abs() <= k.3 / 2.0 && (show_pad || !on_pad(k.1)))
            .map(|k| k.0)
    })
}

fn toggle_mask_key(app: &AppHandle, vk: u32) {
    edit_layer(app, |l| toggle_in(&mut l["mask"]["keys"], vk));
}

fn paint_key(app: &AppHandle, text: &str) -> bool {
    let arrow = match text {
        "\u{F702}" => Some((-1, 0)),
        "\u{F703}" => Some((1, 0)),
        "\u{F700}" => Some((0, -1)),
        "\u{F701}" => Some((0, 1)),
        _ => None,
    };
    if let Some((dx, dy)) = arrow {
        nudge(dx, dy);
        redraw(app);
        return true;
    }
    let cursor = ed(|e| e.cursor);
    match text {
        " " | "\n" => {
            paint(app, &[cursor], false);
            remember_brush();
            redraw(app);
            true
        }
        "\u{7f}" | "\u{8}" => {
            paint(app, &[cursor], true);
            true
        }
        _ => false,
    }
}

fn nudge(dx: i32, dy: i32) {
    let lay = with_view(|v| layout(v));
    let (cursor, show_pad) = ed(|e| (e.cursor, e.show_pad));
    let keys: Vec<_> = lay.iter().filter(|k| show_pad || !on_pad(k.1)).collect();
    let Some(at) = lay.iter().find(|k| k.0 == cursor) else {
        return;
    };
    let next = if dy != 0 {
        keys.iter()
            .filter(|k| k.2 == at.2 + dy)
            .min_by(|a, b| (a.1 - at.1).abs().total_cmp(&(b.1 - at.1).abs()))
            .map(|k| k.0)
    } else {
        let mut row: Vec<_> = keys.iter().filter(|k| k.2 == at.2).collect();
        row.sort_by(|a, b| a.1.total_cmp(&b.1));
        row.iter()
            .position(|k| k.0 == cursor)
            .and_then(|i| row.get((i as i32 + dx).max(-1) as usize))
            .map(|k| k.0)
    };
    if let Some(vk) = next {
        ed(|e| e.cursor = vk);
    }
}

fn current_map(name: &str) -> Value {
    ed(|e| {
        let name = if !name.is_empty() {
            name.to_string()
        } else if !e.paint_name.is_empty() {
            e.paint_name.clone()
        } else {
            "Key map".to_string()
        };
        json!({ "name": name, "map": e.painting.iter().map(|(vk, c)| json!([vk, c])).collect::<Vec<_>>() })
    })
}

fn use_map(app: &AppHandle, m: &Value) {
    ed(|e| {
        e.painting = m["map"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some((p[0].as_u64()? as u32, rgb_of(&p[1]))))
            .collect();
        e.paint_name = m["name"].as_str().unwrap_or_default().to_string();
        e.map_name = e.paint_name.clone();
    });
    set_keys(app, &[], None);
    let map: Vec<Value> = ed(|e| {
        e.sent_at = Some(Instant::now());
        e.painting.iter().map(|(vk, c)| json!([vk, c])).collect()
    });
    edit_layer(app, |l| l["effect"]["map"] = json!(map));
}

fn say(app: &AppHandle, line: String) {
    ed(|e| e.note = line);
    redraw(app);
}

// ---- Randomise

pub fn random(seed: &mut u64) -> f32 {
    if *seed == 0 {
        *seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64)
            | 1;
    }
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 40) as f32 / (1u64 << 24) as f32
}

fn randomised(v: &mut View) -> Option<Value> {
    let entry = find_entry(v, false, &key_of(&edited(v)))?;
    let mut effect = edited(v);
    for p in entry["params"].as_array()? {
        let name = p["name"].as_str()?;
        let c = &p["control"];
        let r = random(&mut v.seed);
        effect[name] = match c["type"].as_str()? {
            "range" => {
                let (lo, hi, step) = (c["min"].as_f64()?, c["max"].as_f64()?, c["step"].as_f64()?);
                let steps = ((hi - lo) / step).round();
                json!(round_to(lo + (r as f64 * steps).round() * step, 4))
            }
            "color" => json!([0, 0, 0].map(|_: u8| (random(&mut v.seed) * 256.0).min(255.0) as u8)),
            "toggle" => json!(r < 0.5),
            _ => match c["options"].as_array() {
                Some(o) if !o.is_empty() => o[((r * o.len() as f32) as usize).min(o.len() - 1)].clone(),
                _ => continue,
            },
        };
    }
    Some(effect)
}

// ---- Undo history of the effect, layers, device effects, brightness, devices and layout

fn undoable(snap: &Value) -> Value {
    let mut rects = serde_json::Map::new();
    let mut levels = serde_json::Map::new();
    for d in snap["devices"].as_array().into_iter().flatten() {
        let id = d["id"].as_str().unwrap_or_default().to_string();
        rects.insert(id.clone(), d["rect"].clone());
        levels.insert(id, json!([d["enabled"], d["brightness"]]));
    }
    json!({
        "effect": snap["effect"], "layers": snap["layers"], "overrides": snap["overrides"],
        "brightness": snap["brightness"], "rects": rects, "levels": levels,
    })
}

/// What changed between two states: a label for the user, and a key that tells one kind of edit from another.
fn difference(a: &Value, b: &Value) -> Option<(String, String)> {
    let empty = serde_json::Map::new();
    let (ea, eb) = (a["effect"].as_object().unwrap_or(&empty), b["effect"].as_object().unwrap_or(&empty));
    let mut fields: Vec<&String> = ea.keys().chain(eb.keys()).filter(|k| ea.get(*k) != eb.get(*k)).collect();
    fields.sort();
    fields.dedup();
    let changed = |key: &str| -> Vec<String> {
        b[key]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(id, v)| a[key].get(id.as_str()).is_some_and(|old| old != *v))
            .map(|(id, _)| id.clone())
            .collect()
    };
    let (moved, tuned) = (changed("rects"), changed("levels"));
    let mut parts: Vec<(&str, String)> = Vec::new();
    if !fields.is_empty() {
        let what = if fields.iter().any(|f| *f == "kind") { "kind".to_string() } else { fields.iter().map(|f| f.as_str()).collect::<Vec<_>>().join(",") };
        parts.push(("effect", what));
    }
    if a["layers"] != b["layers"] {
        parts.push(("layers", String::new()));
    }
    if a["overrides"] != b["overrides"] {
        parts.push(("device effect", String::new()));
    }
    if a["brightness"] != b["brightness"] {
        parts.push(("brightness", String::new()));
    }
    if !tuned.is_empty() {
        parts.push(("device", tuned.join(",")));
    }
    if !moved.is_empty() {
        parts.push(("layout", moved.join(",")));
    }
    if parts.is_empty() {
        return None;
    }
    let label = parts.iter().map(|p| p.0).collect::<Vec<_>>().join(" and ");
    Some((label, format!("{parts:?}")))
}

fn merged(last: &Value, now: &Value) -> Value {
    let mut out = now.clone();
    for key in ["rects", "levels"] {
        let mut map = last[key].as_object().cloned().unwrap_or_default();
        map.extend(now[key].as_object().cloned().unwrap_or_default());
        out[key] = Value::Object(map);
    }
    out
}

fn track(e: &mut Ed, snap: &Value) {
    let h = &mut e.hist;
    if h.quiet > 0 || snap.is_null() {
        return;
    }
    let now = undoable(snap);
    let last = (h.at >= 0).then(|| h.steps.get(h.at as usize).cloned()).flatten();
    let change = last.as_ref().and_then(|l| difference(&l.state, &now));
    let tip = h.at > 0 && h.at as usize == h.steps.len() - 1;
    let recent = h.stamp.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
    match (&change, last) {
        (None, last) => {
            h.at = h.at.max(0);
            let step = match last {
                Some(l) => Step { state: merged(&l.state, &now), ..l },
                None => Step { state: now, label: String::new(), key: String::new() },
            };
            match h.steps.get_mut(h.at as usize) {
                Some(slot) => *slot = step,
                None => h.steps.push(step),
            }
        }
        (Some((_, key)), Some(l)) if tip && l.key == *key && recent => {
            let at = h.at as usize;
            h.steps[at].state = now.clone();
            if difference(&h.steps[at - 1].state, &now).is_none() {
                h.steps.truncate(at);
                h.at -= 1;
            }
        }
        (Some((label, key)), _) => {
            h.steps.truncate((h.at + 1) as usize);
            h.steps.push(Step { state: now, label: label.clone(), key: key.clone() });
            if h.steps.len() > 100 {
                h.steps.remove(0);
            }
            h.at = h.steps.len() as i32 - 1;
        }
    }
    if change.is_some() {
        h.stamp = Some(Instant::now());
    }
}

/// Undo with -1, redo with 1.
fn step(app: &AppHandle, by: i32) {
    let plan = with_view(|v| {
        ed(|e| {
            let h = &mut e.hist;
            let to = h.steps.get((h.at + by).max(-1) as usize)?.state.clone();
            if h.at + by < 0 {
                return None;
            }
            let from = h.sent.clone().unwrap_or_else(|| undoable(&v.snap));
            let label = h.steps[if by < 0 { h.at } else { h.at + 1 } as usize].label.clone();
            h.at += by;
            h.sent = Some(to.clone());
            h.quiet += 1;
            Some((from, to, label, v.snap["devices"].clone()))
        })
    });
    let Some((from, to, label, devices)) = plan else {
        return;
    };
    let verb = if by < 0 { "Undid" } else { "Redid" };
    let note = tr(app, &format!("{verb} {label} change"));
    with_win(|w| w.global::<StagePage>().set_note(note.into()));

    if from["effect"] != to["effect"]
        && let Ok(effect) = serde_json::from_value(to["effect"].clone())
    {
        report(commands::set_effect(app.clone(), shared(app), effect));
    }
    if from["layers"] != to["layers"]
        && let Ok(layers) = serde_json::from_value(to["layers"].clone())
    {
        report(commands::set_layers(app.clone(), shared(app), layers));
    }
    let empty = serde_json::Map::new();
    let (fo, to_o) = (from["overrides"].as_object().unwrap_or(&empty), to["overrides"].as_object().unwrap_or(&empty));
    let mut ids: Vec<&String> = fo.keys().chain(to_o.keys()).collect();
    ids.sort();
    ids.dedup();
    for id in ids {
        if fo.get(id) != to_o.get(id) {
            let effect = to_o.get(id).filter(|v| !v.is_null()).and_then(|v| serde_json::from_value(v.clone()).ok());
            report(commands::set_override(app.clone(), shared(app), id.clone(), effect));
        }
    }
    if from["brightness"] != to["brightness"] {
        let value = to["brightness"].as_f64().unwrap_or(1.0) as f32;
        report(commands::set_brightness(app.clone(), shared(app), value));
    }
    for (id, rect) in to["rects"].as_object().into_iter().flatten() {
        let known = devices.as_array().into_iter().flatten().any(|d| d["id"] == id.as_str());
        let Some(old) = from["rects"].get(id) else {
            continue;
        };
        if !known || (old == rect && from["levels"].get(id) == to["levels"].get(id)) {
            continue;
        }
        let level = &to["levels"][id];
        let r: [f32; 4] = serde_json::from_value(rect.clone()).unwrap_or_default();
        report(commands::set_device(
            app.clone(),
            shared(app),
            id.clone(),
            level[0].as_bool().unwrap_or(true),
            level[1].as_f64().unwrap_or(1.0) as f32,
            r.map(|x| (x * 1e4).round() / 1e4),
        ));
    }
    with_win(|w| {
        let g = w.global::<EffectsPage>();
        ed(|e| {
            g.set_can_undo(e.hist.at > 0);
            g.set_can_redo(((e.hist.at + 1) as usize) < e.hist.steps.len());
        });
    });
    let a = app.clone();
    Timer::single_shot(Duration::from_millis(150), move || {
        let settled = ed(|e| {
            e.hist.quiet -= 1;
            e.hist.quiet == 0
        });
        if settled {
            ed(|e| e.hist.sent = None);
            redraw(&a);
        }
    });
}

/// The name at `i`, with " 1", " 2" and so on when other entries share it.
fn numbered(names: &[&str], i: usize) -> String {
    let same: Vec<usize> = (0..names.len()).filter(|&j| names[j] == names[i]).collect();
    if same.len() < 2 {
        return names[i].to_string();
    }
    format!("{} {}", names[i], same.iter().position(|&j| j == i).unwrap_or(0) + 1)
}

#[cfg(test)]
mod numbered_tests {
    use super::numbered;

    #[test]
    fn numbers_only_repeats() {
        let names = ["RAM", "Mouse", "RAM"];
        assert_eq!(numbered(&names, 0), "RAM 1");
        assert_eq!(numbered(&names, 1), "Mouse");
        assert_eq!(numbered(&names, 2), "RAM 2");
    }
}
