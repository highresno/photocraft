//! fork(pixel-effects): on-image handles of Light Leak, Bokeh and Dust (UPSTREAM.md › Light Leak, Bokeh and
//! Dust). They show whenever the effect is selected in Layers, like the Blur's, and with its
//! settings window open.
//!
//! - A leak: a dot at its centre (drag to move it) and a dot on its ring (drag round to turn it,
//!   in or out to size it).
//! - Bokeh and Dust: the area the marks gather in: its centre, and a dot on its rim to grow or
//!   shrink it (out to the whole picture).
//!
//! Drawn and dragged with the shared handle look and metrics of `hr_fx_handles`.

use egui::Pos2;
use photocraft_engine::hr_light_cmds::{BOKEH, DUST, LIGHT_LEAK};
use serde_json::{Map, Value, json};

use super::hr_fx_handles::{self as handles, GRAB};
use crate::canvas::ViewXform;

/// What a handle sets.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    /// Leak `n` (1-based): its centre, and the point on its ring.
    Centre(usize),
    Tip(usize),
    /// Bokeh's and Dust's area.
    AreaCentre,
    AreaRim,
}

/// Remembers the dragged handle between frames.
const HELD: &str = "__hrLightHandle";

fn command(f: &Map<String, Value>) -> &str {
    f.get("__command").and_then(Value::as_str).unwrap_or_default()
}

/// Whether `f` is one of these effects, with bounds to place its handles in.
pub(crate) fn owns(f: &Map<String, Value>) -> bool {
    matches!(command(f), LIGHT_LEAK | BOKEH | DUST) && handles::bounds(f).is_some()
}

fn num(f: &Map<String, Value>, key: &str, d: f64) -> f64 {
    f.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d)
}

fn short(b: [f64; 4]) -> f64 {
    (b[2] - b[0]).min(b[3] - b[1]).max(1.0)
}

fn half_diag(b: [f64; 4]) -> f64 {
    ((b[2] - b[0]).powi(2) + (b[3] - b[1]).powi(2)).sqrt() * 0.5
}

/// Every handle in document points, with the circle it sits on (centre, radius) for drawing.
fn parts(f: &Map<String, Value>, b: [f64; 4]) -> Vec<(Part, [f64; 2], Option<([f64; 2], f64)>)> {
    let mut out = Vec::new();
    if command(f) == LIGHT_LEAK {
        let n = num(f, "leaks", 3.0).round().clamp(1.0, 5.0) as usize;
        for i in 1..=n {
            let c = handles::to_doc(b, num(f, &format!("x{i}"), 0.5), num(f, &format!("y{i}"), 0.5));
            let r = num(f, &format!("size{i}"), 30.0) / 100.0 * short(b);
            let a = num(f, &format!("angle{i}"), 0.0).to_radians();
            out.push((Part::Centre(i), c, None));
            out.push((Part::Tip(i), [c[0] + r * a.cos(), c[1] + r * a.sin()], Some((c, r))));
        }
    } else {
        let c = handles::to_doc(b, num(f, "centerX", 0.5), num(f, "centerY", 0.5));
        let r = num(f, "spread", 100.0).clamp(0.0, 100.0) / 100.0 * half_diag(b);
        out.push((Part::AreaCentre, c, None));
        out.push((Part::AreaRim, [c[0] + r, c[1]], Some((c, r))));
    }
    out
}

fn nearest(f: &Map<String, Value>, b: [f64; 4], xf: &ViewXform, at: Pos2) -> Option<(usize, f32)> {
    parts(f, b).iter().enumerate().map(|(i, p)| (i, handles::screen(xf, p.1).distance(at))).min_by(|a, c| a.1.total_cmp(&c.1))
}

/// Whether screen point `at` is on a handle.
pub(crate) fn hits(f: &Map<String, Value>, xf: &ViewXform, at: Pos2) -> bool {
    handles::bounds(f).and_then(|b| nearest(f, b, xf, at)).is_some_and(|(_, d)| d <= GRAB)
}

/// The pointer on the image (see `hr_fx_handles::canvas_on`). A press grabs the handle under it;
/// a press elsewhere leaves the effect alone.
pub(crate) fn canvas_on(f: &mut Map<String, Value>, ctx: &egui::Context, xf: &ViewXform, over: Pos2, press: Option<Pos2>) -> bool {
    let Some(b) = handles::bounds(f) else { return false };
    let hovering = nearest(f, b, xf, over).is_some_and(|(_, d)| d <= GRAB);
    let (start, down) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    ctx.set_cursor_icon(if hovering || f.contains_key(HELD) { egui::CursorIcon::Grab } else { egui::CursorIcon::Default });
    if !down && press.is_none() {
        f.remove(HELD);
        return true;
    }
    let Some(at) = press else { return true };
    if start {
        match nearest(f, b, xf, at).filter(|(_, d)| *d <= GRAB) {
            Some((i, _)) => f.insert(HELD.into(), json!(i)),
            None => f.remove(HELD),
        };
    }
    let Some(part) = f.get(HELD).and_then(Value::as_u64).and_then(|i| parts(f, b).get(i as usize).map(|p| p.0)) else { return true };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let d = xf.to_doc(at);
    let frac = |v: f64, lo: f64, hi: f64| (((v - lo) / (hi - lo)).clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
    let (fx, fy) = (frac(d[0], b[0], b[2]), frac(d[1], b[1], b[3]));
    match part {
        Part::Centre(i) => {
            f.insert(format!("x{i}"), json!(fx));
            f.insert(format!("y{i}"), json!(fy));
        }
        Part::Tip(i) => {
            let c = handles::to_doc(b, num(f, &format!("x{i}"), 0.5), num(f, &format!("y{i}"), 0.5));
            let (dx, dy) = (d[0] - c[0], d[1] - c[1]);
            let size = ((dx * dx + dy * dy).sqrt() / short(b) * 100.0).clamp(1.0, 200.0);
            f.insert(format!("size{i}"), json!(size.round()));
            f.insert(format!("angle{i}"), json!(dy.atan2(dx).to_degrees().round()));
        }
        Part::AreaCentre => {
            f.insert("centerX".into(), json!(fx));
            f.insert("centerY".into(), json!(fy));
        }
        Part::AreaRim => {
            let c = handles::to_doc(b, num(f, "centerX", 0.5), num(f, "centerY", 0.5));
            let r = ((d[0] - c[0]).powi(2) + (d[1] - c[1]).powi(2)).sqrt();
            f.insert("spread".into(), json!((r / half_diag(b) * 100.0).clamp(1.0, 100.0).round()));
        }
    }
    ctx.request_repaint();
    true
}

/// The line under the form saying what the handles do.
pub(crate) fn hint(f: &Map<String, Value>) -> &'static str {
    if command(f) == LIGHT_LEAK {
        tl!("Drag a leak's centre on the image to move it, and the dot on its ring to turn and size it.")
    } else {
        tl!("Drag the circle's centre on the image to move the area, and the dot on its rim to grow or shrink it.")
    }
}

/// Draw the handles over the image.
pub(crate) fn draw(f: &Map<String, Value>, painter: &egui::Painter, xf: &ViewXform) {
    let Some(b) = handles::bounds(f) else { return };
    let held = f.get(HELD).and_then(Value::as_u64).map(|i| i as usize);
    let parts = parts(f, b);
    for (i, (_, at, circle)) in parts.iter().enumerate() {
        let p = handles::screen(xf, *at);
        if let Some((c, r)) = circle {
            let c = handles::screen(xf, *c);
            handles::ring(painter, c, (r * f64::from(xf.zoom)) as f32);
            handles::segment(painter, c, p);
        }
        handles::dot(painter, p, held == Some(i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leak_has_a_centre_and_a_tip_on_its_ring() {
        let mut f = Map::new();
        f.insert("__command".into(), json!(LIGHT_LEAK));
        f.insert("leaks".into(), json!(2));
        f.insert("x1".into(), json!(0.5));
        f.insert("y1".into(), json!(0.5));
        f.insert("size1".into(), json!(25));
        f.insert("angle1".into(), json!(90));
        let p = parts(&f, [0.0, 0.0, 400.0, 200.0]);
        assert_eq!(p.len(), 4);
        // 25 % of the shorter side (200) below the centre.
        assert!((p[1].1[0] - 200.0).abs() < 1e-6 && (p[1].1[1] - 150.0).abs() < 1e-6, "{:?}", p[1]);
    }
}
