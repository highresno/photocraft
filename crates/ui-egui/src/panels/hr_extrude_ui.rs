//! fork(pixel-effects): Extrude's form and on-image handles (UPSTREAM.md › Extrude).
//!
//! The form shows the fields the Type, Side Color and light in use have. The handles show whenever
//! the effect is selected in Layers, like the other effect handles, and with its window open:
//! - Straight: an arrow from the middle of the layer to where its back lies; drag its tip to set
//!   Angle and Depth together.
//! - Vanishing Point: a dot at the point, and one on the line to it that sets the Depth.
//!
//! Drawn and dragged with the shared handle look and metrics of `hr_fx_handles`.

use egui::Pos2;
use photocraft_engine::hr_extrude_cmds::EXTRUDE;
use serde_json::{Map, Value, json};

use super::hr_fx_handles::{self as handles, GRAB};
use crate::PhotocraftApp;
use crate::canvas::ViewXform;

/// Remembers the dragged handle between frames ([`Part`]'s number).
const HELD: &str = "__hrExtrudeHandle";
/// The middle of the layer's own content, `[x, y]` in document pixels, where the handles start.
const FROM: &str = "__hrExtrudeFrom";

fn command(f: &Map<String, Value>) -> &str {
    f.get("__command").and_then(Value::as_str).unwrap_or_default()
}

fn num(f: &Map<String, Value>, key: &str, d: f64) -> f64 {
    f.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d)
}

fn vanishing(f: &Map<String, Value>) -> bool {
    f.get("type").and_then(Value::as_str) == Some("vanishingPoint")
}

/// Whether the form leaves out field `key` of `cmd` for the chosen options.
pub(crate) fn hidden(cmd: &str, key: &str, f: &Map<String, Value>) -> bool {
    if cmd != EXTRUDE {
        return false;
    }
    let side = f.get("sideColor").and_then(Value::as_str).unwrap_or("fromFront");
    match key {
        "angle" | "depth" => vanishing(f),
        "pointDepth" | "pointX" | "pointY" | "lockToImage" => !vanishing(f),
        "darken" => side != "fromFront",
        "color" => side != "color",
        "gradient" => side != "gradient",
        "lightAngle" => f.get("useGlobalLight").and_then(Value::as_bool).unwrap_or(true),
        _ => false,
    }
}

/// The name of field `key` of `cmd` where it isn't the key's own: both types call theirs Depth.
pub(crate) fn label(cmd: &str, key: &str) -> Option<String> {
    (cmd == EXTRUDE && key == "pointDepth").then(|| tl!("Depth").to_string())
}

/// Notes in `f` where the handles of an Extrude on `layer` start.
pub(crate) fn place(app: &PhotocraftApp, layer: photocraft_doc::LayerId, f: &mut Map<String, Value>) {
    if command(f) != EXTRUDE {
        return;
    }
    if let Some(b) = app.session.active().and_then(|st| photocraft_engine::hr_extrude_cmds::front_box(&st.doc, layer)) {
        f.insert(FROM.into(), json!([f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0]));
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    /// Straight: the arrow's tip.
    Tip = 0,
    Point = 1,
    /// Vanishing Point: how far toward the point.
    Depth = 2,
}

fn from(f: &Map<String, Value>, b: [f64; 4]) -> [f64; 2] {
    let at = |i: usize| f.get(FROM).and_then(|v| v.get(i)).and_then(Value::as_f64).filter(|v| v.is_finite());
    [at(0).unwrap_or((b[0] + b[2]) / 2.0), at(1).unwrap_or((b[1] + b[3]) / 2.0)]
}

/// Every handle in document points.
fn parts(f: &Map<String, Value>, b: [f64; 4]) -> Vec<(Part, [f64; 2])> {
    let o = from(f, b);
    if vanishing(f) {
        let p = handles::to_doc(b, num(f, "pointX", 0.5), num(f, "pointY", 1.0));
        let k = num(f, "pointDepth", 30.0).clamp(0.0, 100.0) / 100.0;
        return vec![(Part::Point, p), (Part::Depth, [o[0] + (p[0] - o[0]) * k, o[1] + (p[1] - o[1]) * k])];
    }
    let (a, d) = (num(f, "angle", -45.0).to_radians(), num(f, "depth", 60.0));
    vec![(Part::Tip, [o[0] + a.cos() * d, o[1] - a.sin() * d])]
}

/// Sets what handle `part` dragged to document point `d` stands for.
fn drag(f: &mut Map<String, Value>, b: [f64; 4], part: Part, d: [f64; 2]) {
    let o = from(f, b);
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    match part {
        Part::Tip => {
            let (dx, dy) = (d[0] - o[0], d[1] - o[1]);
            let len = dx.hypot(dy);
            if len >= 1.0 {
                f.insert("angle".into(), json!(tenth((-dy).atan2(dx).to_degrees())));
            }
            f.insert("depth".into(), json!(tenth(len.min(2000.0))));
        }
        Part::Point => {
            let frac = |v: f64, lo: f64, hi: f64| (((v - lo) / (hi - lo)).clamp(-10.0, 10.0) * 10_000.0).round() / 10_000.0;
            f.insert("pointX".into(), json!(frac(d[0], b[0], b[2])));
            f.insert("pointY".into(), json!(frac(d[1], b[1], b[3])));
        }
        Part::Depth => {
            let p = handles::to_doc(b, num(f, "pointX", 0.5), num(f, "pointY", 1.0));
            let v = [p[0] - o[0], p[1] - o[1]];
            let l = v[0] * v[0] + v[1] * v[1];
            if l > 1.0 {
                let k = ((d[0] - o[0]) * v[0] + (d[1] - o[1]) * v[1]) / l;
                f.insert("pointDepth".into(), json!(tenth(k.clamp(0.0, 1.0) * 100.0)));
            }
        }
    }
}

/// Whether `f` is an Extrude, with bounds to place its handles in.
pub(crate) fn owns(f: &Map<String, Value>) -> bool {
    command(f) == EXTRUDE && handles::bounds(f).is_some()
}

fn nearest(f: &Map<String, Value>, b: [f64; 4], xf: &ViewXform, at: Pos2) -> Option<Part> {
    parts(f, b).into_iter().map(|(p, d)| (p, handles::screen(xf, d).distance(at))).filter(|(_, d)| *d <= GRAB).min_by(|a, c| a.1.total_cmp(&c.1)).map(|(p, _)| p)
}

/// Whether screen point `at` is on a handle.
pub(crate) fn hits(f: &Map<String, Value>, xf: &ViewXform, at: Pos2) -> bool {
    handles::bounds(f).is_some_and(|b| nearest(f, b, xf, at).is_some())
}

/// The pointer on the image (see `hr_fx_handles::canvas_on`). A press grabs the handle under it;
/// elsewhere it leaves the effect alone.
pub(crate) fn canvas_on(f: &mut Map<String, Value>, ctx: &egui::Context, xf: &ViewXform, over: Pos2, press: Option<Pos2>) -> bool {
    let Some(b) = handles::bounds(f) else { return false };
    let (start, down) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    let hovering = nearest(f, b, xf, over).is_some();
    ctx.set_cursor_icon(if hovering || f.contains_key(HELD) { egui::CursorIcon::Grab } else { egui::CursorIcon::Default });
    if !down && press.is_none() {
        f.remove(HELD);
        return true;
    }
    let Some(at) = press else { return true };
    if start {
        match nearest(f, b, xf, at) {
            Some(p) => f.insert(HELD.into(), json!(p as u64)),
            None => f.remove(HELD),
        };
    }
    let part = match f.get(HELD).and_then(Value::as_u64) {
        Some(0) => Part::Tip,
        Some(1) => Part::Point,
        Some(2) => Part::Depth,
        _ => return true,
    };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    drag(f, b, part, xf.to_doc(at));
    ctx.request_repaint();
    true
}

/// Draw the handles over the image.
pub(crate) fn draw(f: &Map<String, Value>, painter: &egui::Painter, xf: &ViewXform) {
    let Some(b) = handles::bounds(f) else { return };
    let held = f.get(HELD).and_then(Value::as_u64);
    let list = parts(f, b);
    if let Some((_, end)) = list.first() {
        handles::segment(painter, handles::screen(xf, from(f, b)), handles::screen(xf, *end));
    }
    for (part, at) in list {
        handles::dot(painter, handles::screen(xf, at), held == Some(part as u64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(kind: &str) -> Map<String, Value> {
        let v = json!({"__command": EXTRUDE, "__bounds": [0.0, 0.0, 400.0, 200.0], FROM: [100.0, 100.0], "type": kind,
            "angle": 30.0, "depth": 50.0, "pointX": 0.75, "pointY": 0.5, "pointDepth": 40.0});
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn every_handle_gives_back_the_settings_it_shows() {
        for (kind, keys) in [("straight", vec!["angle", "depth"]), ("vanishingPoint", vec!["pointX", "pointY", "pointDepth"])] {
            let was = fields(kind);
            let b = handles::bounds(&was).unwrap();
            for (part, at) in parts(&was, b) {
                let mut f = was.clone();
                drag(&mut f, b, part, at);
                for k in &keys {
                    assert!((num(&f, k, -1.0) - num(&was, k, -2.0)).abs() < 0.1, "{part:?} {k}: {}", f[*k]);
                }
            }
        }
    }

    #[test]
    fn the_form_shows_what_the_type_uses() {
        let shown = |f: &Map<String, Value>| ["angle", "depth", "pointDepth", "lockToImage", "darken", "color", "gradient", "lightAngle"].into_iter().filter(|k| !hidden(EXTRUDE, k, f)).collect::<Vec<_>>();
        let mut f = fields("straight");
        assert_eq!(shown(&f), ["angle", "depth", "darken"]);
        f.insert("type".into(), json!("vanishingPoint"));
        f.insert("sideColor".into(), json!("gradient"));
        f.insert("useGlobalLight".into(), json!(false));
        assert_eq!(shown(&f), ["pointDepth", "lockToImage", "gradient", "lightAngle"]);
    }
}
