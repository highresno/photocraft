//! fork(pixel-effects): the commands of Light Leak, Bokeh and Dust (UPSTREAM.md › Light Leak, Bokeh and
//! Dust). They run through [`crate::filters::run_filter`] like every filter, so they are live
//! Effects on every kind of layer; registered after the other light effects (`hr_looks_cmds`) so
//! the Effects menu keeps their order.
//!
//! Every value is a flat number, choice or colour in the params, so each can be keyframed
//! (`hr_anim_params`): a leak's place, size and angle are `x1`, `y1`, `size1`, `angle1` … `x5`.
//! Presets are named sets of values ([`preset_fields`]) the form fills in.

use std::sync::OnceLock;

use photocraft_algo::FilterParams;
use photocraft_algo::hr_looks::light_leak::{self, Kind, Leak, MAX_LEAKS};
use photocraft_algo::hr_looks::{Look, Source, bokeh, dust};
use serde_json::{Map, Value, json};

use crate::commands::CommandSpec;

pub const LIGHT_LEAK: &str = "filter.render.hrLightLeak";
pub const BOKEH: &str = "filter.render.hrBokeh";
pub const DUST: &str = "filter.render.hrDust";

/// Every command id here.
pub const IDS: [&str; 3] = [LIGHT_LEAK, BOKEH, DUST];

/// The preset that matches no list (a value changed by hand).
pub const CUSTOM: &str = "Custom";

fn f(p: &Value, k: &str, d: f32) -> f32 {
    p.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32)
}

fn s<'a>(p: &'a Value, k: &str, d: &'a str) -> &'a str {
    p.get(k).and_then(Value::as_str).unwrap_or(d)
}

fn seed(p: &Value) -> u32 {
    p.get("seed").and_then(Value::as_f64).filter(|v| v.is_finite()).map_or(0, |v| v.clamp(0.0, f64::from(u32::MAX)) as u32)
}

/// `[r, g, b]` (0–1) or `#rrggbb`.
fn rgb(p: &Value, k: &str, d: [f32; 3]) -> [f32; 3] {
    match p.get(k) {
        Some(Value::Array(a)) if a.len() >= 3 => std::array::from_fn(|j| a.get(j).and_then(Value::as_f64).map_or(d[j], |v| v as f32)),
        Some(Value::String(h)) if h.len() == 7 && h.starts_with('#') => {
            let ch = |j: usize| h.get(j..j + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).map_or(0.0, |v| f32::from(v) / 255.0);
            [ch(1), ch(3), ch(5)]
        }
        _ => d,
    }
}

fn source(p: &Value) -> Source {
    if s(p, "source", "scatter") == "brightAreas" { Source::BrightAreas } else { Source::Scatter }
}

/// The leaks of a Light Leak's params: `leaks` of them, each from `x1`, `y1`, `size1`, `angle1`,
/// `type1` …, a missing value from the seed's layout.
fn leaks(p: &Value) -> Vec<Leak> {
    let layout = light_leak::layout(seed(p));
    let n = f(p, "leaks", 3.0).round().clamp(1.0, MAX_LEAKS as f32) as usize;
    layout
        .iter()
        .take(n)
        .enumerate()
        .map(|(i, d)| {
            let k = |name: &str| format!("{name}{}", i + 1);
            Leak {
                x: f(p, &k("x"), d.x),
                y: f(p, &k("y"), d.y),
                size: f(p, &k("size"), d.size),
                angle: f(p, &k("angle"), d.angle),
                kind: match p.get(k("type")).and_then(Value::as_str) {
                    Some("edge") => Kind::Edge,
                    Some(_) => Kind::Blob,
                    None => d.kind,
                },
            }
        })
        .collect()
}

/// The params a new seed gives the leaks (the form's Random button): `x1`, `y1`, `size1`,
/// `angle1`, `type1` … for all five.
pub fn leak_fields(seed: u32) -> Map<String, Value> {
    let mut m = Map::new();
    for (i, l) in light_leak::layout(seed).iter().enumerate() {
        let n = i + 1;
        m.insert(format!("x{n}"), json!(l.x));
        m.insert(format!("y{n}"), json!(l.y));
        m.insert(format!("size{n}"), json!(l.size));
        m.insert(format!("angle{n}"), json!(l.angle));
        m.insert(format!("type{n}"), json!(if l.kind == Kind::Edge { "edge" } else { "blob" }));
    }
    m
}

/// The filter params for one of our ids, `None` for any other id.
pub(crate) fn params_for(id: &str, p: &Value) -> Option<FilterParams> {
    let look = match id {
        LIGHT_LEAK => {
            let d = light_leak::Settings::default();
            Look::LightLeak(light_leak::Settings {
                leaks: leaks(p),
                intensity: f(p, "intensity", d.intensity),
                softness: f(p, "softness", d.softness),
                tint: rgb(p, "tint", d.tint),
                image_color: f(p, "imageColor", d.image_color),
                prism: p.get("prism").and_then(Value::as_bool).unwrap_or(d.prism),
                prism_strength: f(p, "prismStrength", d.prism_strength),
                prism_width: f(p, "prismWidth", d.prism_width),
                prism_angle: f(p, "prismAngle", d.prism_angle),
                seed: seed(p),
                colors: Default::default(),
            })
        }
        BOKEH => {
            let d = bokeh::Settings::default();
            Look::Bokeh(bokeh::Settings {
                seed: seed(p),
                source: source(p),
                threshold: f(p, "threshold", d.threshold),
                amount: f(p, "amount", d.amount),
                size: f(p, "size", d.size),
                size_variation: f(p, "sizeVariation", d.size_variation),
                blades: f(p, "blades", d.blades),
                rotation: f(p, "angle", d.rotation),
                edge: f(p, "edge", d.edge),
                softness: f(p, "softness", d.softness),
                brightness: f(p, "brightness", d.brightness),
                tint: rgb(p, "tint", d.tint),
                image_color: f(p, "imageColor", d.image_color),
                center_x: f(p, "centerX", d.center_x),
                center_y: f(p, "centerY", d.center_y),
                spread: f(p, "spread", d.spread),
                drift: f(p, "drift", d.drift),
                sprites: Default::default(),
            })
        }
        DUST => {
            let d = dust::Settings::default();
            Look::Dust(dust::Settings {
                seed: seed(p),
                source: source(p),
                threshold: f(p, "threshold", d.threshold),
                amount: f(p, "amount", d.amount),
                size: f(p, "size", d.size),
                hairs: f(p, "hairs", d.hairs),
                depth: f(p, "depth", d.depth),
                brightness: f(p, "brightness", d.brightness),
                tint: rgb(p, "tint", d.tint),
                image_color: f(p, "imageColor", d.image_color),
                center_x: f(p, "centerX", d.center_x),
                center_y: f(p, "centerY", d.center_y),
                spread: f(p, "spread", d.spread),
                drift: f(p, "drift", d.drift),
                sprites: Default::default(),
            })
        }
        _ => return None,
    };
    Some(FilterParams::HrLook(look))
}

/// The presets of `command`, in menu order (the first is the defaults), as `(name, values)`.
fn presets(command: &str) -> &'static [(&'static str, &'static str)] {
    match command {
        LIGHT_LEAK => &[
            (
                "Prism",
                r##"{"intensity":100,"softness":30,"tint":"#ffe6c7","imageColor":40,"prism":true,"prismStrength":70,"prismWidth":40,"prismAngle":0}"##,
            ),
            (
                "Warm Film",
                r##"{"intensity":120,"softness":60,"tint":"#ff7a33","imageColor":10,"prism":false,"prismStrength":70,"prismWidth":40,"prismAngle":0}"##,
            ),
            (
                "Cool Light",
                r##"{"intensity":90,"softness":45,"tint":"#a6d4ff","imageColor":30,"prism":true,"prismStrength":40,"prismWidth":60,"prismAngle":90}"##,
            ),
        ],
        BOKEH => &[
            (
                "Night City",
                r##"{"amount":35,"size":50,"sizeVariation":60,"blades":8,"angle":0,"edge":40,"softness":15,"brightness":60,"tint":"#ffffff","imageColor":80}"##,
            ),
            (
                "Glitter",
                r##"{"amount":70,"size":15,"sizeVariation":40,"blades":6,"angle":0,"edge":20,"softness":5,"brightness":110,"tint":"#ffe9b0","imageColor":50}"##,
            ),
            ("Soft", r##"{"amount":25,"size":80,"sizeVariation":70,"blades":0,"angle":0,"edge":10,"softness":60,"brightness":45,"tint":"#ffffff","imageColor":90}"##),
        ],
        DUST => &[
            ("Fine", r##"{"amount":40,"size":20,"hairs":20,"depth":40,"brightness":80,"tint":"#ffffff","imageColor":20}"##),
            ("Heavy", r##"{"amount":80,"size":30,"hairs":60,"depth":60,"brightness":100,"tint":"#ffffff","imageColor":20}"##),
            ("Snow", r##"{"amount":55,"size":60,"hairs":0,"depth":70,"brightness":120,"tint":"#ffffff","imageColor":0}"##),
        ],
        _ => &[],
    }
}

/// The values preset `name` of `command` sets; `None` for Custom or an unknown name.
pub fn preset_fields(command: &str, name: &str) -> Option<Map<String, Value>> {
    let (_, values) = presets(command).iter().find(|(n, _)| *n == name)?;
    serde_json::from_str::<Value>(values).ok()?.as_object().cloned()
}

/// Whether `command` is one of ours (it has presets).
pub fn owns(command: &str) -> bool {
    IDS.contains(&command)
}

/// The Light Leak params notation, with the five leaks' defaults from seed 0's layout.
fn light_leak_spec() -> &'static str {
    static SPEC: OnceLock<String> = OnceLock::new();
    SPEC.get_or_init(|| {
        let mut s = String::from(
            r##"{"preset":"Prism|Warm Film|Cool Light|Custom"="Prism","seed":u32=0,"leaks":1..5=3,"intensity":0..200=100,"softness":0..100=30,"tint":color=#ffe6c7,"imageColor":0..100=40,"prism":bool=true,"prismStrength":0..100=70,"prismWidth":0..100=40,"prismAngle":-180..180=0"##,
        );
        for (i, l) in light_leak::layout(0).iter().enumerate() {
            let n = i + 1;
            let kind = if l.kind == Kind::Edge { "edge" } else { "blob" };
            s.push_str(&format!(
                r#","type{n}":"blob|edge"="{kind}","size{n}":1..200={},"angle{n}":-180..180={},"x{n}":0..1={},"y{n}":0..1={}"#,
                l.size, l.angle, l.x, l.y
            ));
        }
        s.push_str(
            "} (stray light: up to five leaks, each a Blob (a soft glow round a bright crescent whose edges split into a rainbow with prism on) or an Edge (warm film burn from the frame's edge). x/y: fractions of the canvas; size: % of its shorter side; seed places all five at random. imageColor mixes the tint toward the picture's colour under each leak)",
        );
        s
    })
}

macro_rules! cmd {
    ($id:expr, $label:literal, $params:expr) => {
        CommandSpec {
            id: $id,
            label: $label,
            menu: &["Filter", "Render"],
            shortcut: None,
            params: $params,
            enabled: crate::filters::has_filterable_layer,
            run: |s, p| crate::filters::run_filter(s, $id, p),
            journal: true,
        }
    };
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        cmd!(LIGHT_LEAK, "Light Leak…", light_leak_spec()),
        cmd!(
            BOKEH,
            "Bokeh…",
            r##"{"preset":"Night City|Glitter|Soft|Custom"="Night City","seed":u32=0,"source":"scatter|brightAreas"="scatter","threshold":0..100=70,"amount":0..100=35,"size":1..100=50,"sizeVariation":0..100=60,"blades":0..12=8,"angle":-180..180=0,"edge":0..100=40,"softness":0..100=15,"brightness":0..200=60,"tint":color=#ffffff,"imageColor":0..100=80,"centerX":0..1=0.5,"centerY":0..1=0.5,"spread":0..100=100,"drift":-1000..1000=0} (out-of-focus discs of light. blades: the aperture's sides, under 3 = round; edge: the bright rim. source: scatter = at random in the area, brightAreas = where the picture is brighter than threshold. Area: centerX/centerY (fractions of the canvas) and spread (% of half the diagonal; 100 = everywhere). drift moves every disc along its own path: key it to animate)"##
        ),
        cmd!(
            DUST,
            "Dust…",
            r##"{"preset":"Fine|Heavy|Snow|Custom"="Fine","seed":u32=0,"source":"scatter|brightAreas"="scatter","threshold":0..100=60,"amount":0..100=40,"size":1..100=20,"hairs":0..100=20,"depth":0..100=40,"brightness":0..200=80,"tint":color=#ffffff,"imageColor":0..100=20,"centerX":0..1=0.5,"centerY":0..1=0.5,"spread":0..100=100,"drift":-1000..1000=0} (specks and hairs floating in the light; depth: how many specks are near the lens (big, soft, faint). source, area and drift as Bokeh)"##
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_builds_its_look_from_empty_and_hostile_params() {
        for id in IDS {
            assert!(params_for(id, &Value::Null).is_some(), "{id}");
            let hostile = json!({"seed": -4, "leaks": 1e30, "x1": "a", "size2": f64::MAX, "amount": -1, "blades": 1e9, "tint": "#zz", "source": 3, "drift": f64::MIN});
            assert!(params_for(id, &hostile).is_some(), "{id}");
        }
        assert!(params_for("filter.blur.gaussianBlur", &Value::Null).is_none());
    }

    #[test]
    fn the_first_preset_is_the_defaults() {
        for id in IDS {
            let spec = specs().into_iter().find(|c| c.id == id).map(|c| c.params).unwrap_or_default();
            let (name, _) = presets(id)[0];
            for (k, v) in preset_fields(id, name).unwrap() {
                let shown = match &v {
                    Value::String(s) => s.clone(),
                    Value::Bool(b) => b.to_string(),
                    n => n.to_string(),
                };
                assert!(spec.contains(&format!("\"{k}\":")) && spec.contains(&shown), "{id} {k}={shown}");
            }
        }
    }

    #[test]
    fn a_seed_places_the_leaks_the_params_do_not_set() {
        let a = leaks(&json!({"seed": 1, "leaks": 5}));
        let b = leaks(&json!({"seed": 2, "leaks": 5}));
        assert_eq!(a.len(), 5);
        assert_ne!(a, b);
        let mut p = json!({"seed": 1, "leaks": 2});
        p["x1"] = json!(0.9);
        assert_eq!(leaks(&p)[0].x, 0.9);
        assert_eq!(leaks(&p)[1], a[1]);
    }
}
