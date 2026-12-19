//! fork(pixel-effects): on-image handles of the Distort effects (Magnus, 2026-12-19; UPSTREAM.md ›
//! Distort effects). They show whenever the effect is selected in Layers, like the other effect
//! handles, and with its settings window open.
//!
//! - Twirl, Pinch, Spherize, Pond Ripple and Polar Coordinates: the ellipse they work in, a dot at
//!   its centre (drag to move it) and one on its right and bottom edge (drag to size it).
//! - Shear: its curve drawn down the image; drag a point (up and down along the image, sideways to
//!   bend), press the curve to add a point, double-click a point to remove it (the top and bottom
//!   ones stay). The curve box in the form shows the same points.
//!
//! Drawn and dragged with the shared handle look and metrics of `hr_fx_handles`.

use egui::Pos2;
use serde_json::{Map, Value, json};

use super::hr_fx_handles::{self as handles, GRAB};
use crate::canvas::ViewXform;
use crate::dialogs::hr_shear_curve::{self as shear, SHEAR};

/// Remembers the dragged handle between frames.
const HELD: &str = "__hrDistortHandle";
/// fork(pixel-effects): the Shear point last taken (index in the sorted points), which Delete removes.
const PICKED: &str = "__hrShearPicked";

fn command(f: &Map<String, Value>) -> &str {
    f.get("__command").and_then(Value::as_str).unwrap_or_default()
}

fn num(f: &Map<String, Value>, key: &str, d: f64) -> f64 {
    f.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d)
}

fn centred(f: &Map<String, Value>) -> bool {
    photocraft_engine::cmd::hr_fx_centre::is_centred(command(f))
}

/// Whether `f` is a Distort effect with handles, with bounds to place them in.
pub(crate) fn owns(f: &Map<String, Value>) -> bool {
    (centred(f) || command(f) == SHEAR) && handles::bounds(f).is_some()
}

/// The ellipse of a centred distortion in document pixels: centre and half-axes.
fn ellipse(f: &Map<String, Value>, b: [f64; 4]) -> ([f64; 2], f64, f64) {
    let c = handles::to_doc(b, num(f, "centerX", 0.5), num(f, "centerY", 0.5));
    let half = |k: &str, side: f64| num(f, k, side / 2.0).clamp(1.0, 30_000.0);
    (c, half("radiusX", b[2] - b[0]), half("radiusY", b[3] - b[1]))
}

/// Shear's points in document pixels: `t` down the bounds, offset in half-widths from the middle.
fn shear_point(b: [f64; 4], p: [f32; 2]) -> [f64; 2] {
    let mid = (b[0] + b[2]) / 2.0;
    [mid + f64::from(p[1]) * (b[2] - b[0]) / 2.0, b[1] + f64::from(p[0]) * (b[3] - b[1])]
}

fn shear_value(b: [f64; 4], d: [f64; 2]) -> [f32; 2] {
    let mid = (b[0] + b[2]) / 2.0;
    [((d[1] - b[1]) / (b[3] - b[1])).clamp(0.0, 1.0) as f32, ((d[0] - mid) / ((b[2] - b[0]) / 2.0)).clamp(-1.0, 1.0) as f32]
}

/// Every handle in document points.
fn spots(f: &Map<String, Value>, b: [f64; 4]) -> Vec<[f64; 2]> {
    if command(f) == SHEAR {
        return shear::points(f).into_iter().map(|p| shear_point(b, p)).collect();
    }
    let (c, rx, ry) = ellipse(f, b);
    vec![c, [c[0] + rx, c[1]], [c[0], c[1] + ry]]
}

fn nearest(f: &Map<String, Value>, b: [f64; 4], xf: &ViewXform, at: Pos2) -> Option<(usize, f32)> {
    spots(f, b).iter().enumerate().map(|(i, p)| (i, handles::screen(xf, *p).distance(at))).min_by(|a, c| a.1.total_cmp(&c.1))
}

/// Where Shear's curve passes on screen, top to bottom.
fn shear_line(f: &Map<String, Value>, b: [f64; 4], xf: &ViewXform) -> Vec<Pos2> {
    let pts = shear::points(f);
    (0..=64).map(|k| k as f32 / 64.0).map(|t| handles::screen(xf, shear_point(b, [t, photocraft_algo::shear_curve_at(&pts, t)]))).collect()
}

/// Whether screen point `at` is on a handle (or on Shear's curve, where a press adds a point).
/// Whether a Shear point Delete can remove is selected (not one of the two ends).
pub(crate) fn point_selected(f: &Map<String, Value>) -> bool {
    let n = shear::points(f).len();
    command(f) == SHEAR && f.get(PICKED).and_then(Value::as_u64).is_some_and(|i| i > 0 && (i as usize) + 1 < n && n > 2)
}

/// Removes the selected Shear point (the ends stay). Returns whether one went.
pub(crate) fn delete_selected(f: &mut Map<String, Value>) -> bool {
    if !point_selected(f) {
        return false;
    }
    let Some(i) = f.remove(PICKED).and_then(|v| v.as_u64()).map(|i| i as usize) else { return false };
    let mut pts = shear::points(f);
    pts.sort_by(|a, c| a[0].total_cmp(&c[0]));
    if i < pts.len() {
        pts.remove(i);
        shear::store(f, pts);
    }
    true
}

pub(crate) fn hits(f: &Map<String, Value>, xf: &ViewXform, at: Pos2) -> bool {
    let Some(b) = handles::bounds(f) else { return false };
    nearest(f, b, xf, at).is_some_and(|(_, d)| d <= GRAB) || (command(f) == SHEAR && on_line(&shear_line(f, b, xf), at))
}

fn on_line(line: &[Pos2], at: Pos2) -> bool {
    line.windows(2).any(|w| {
        let (a, c) = (w[0], w[1]);
        let ab = c - a;
        let t = ((at - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
        (a + ab * t).distance(at) <= GRAB * 0.75
    })
}

/// The pointer on the image (see `hr_fx_handles::canvas_on`). A press grabs the handle under it;
/// on Shear's curve it adds a point there; elsewhere it leaves the effect alone.
pub(crate) fn canvas_on(f: &mut Map<String, Value>, ctx: &egui::Context, xf: &ViewXform, over: Pos2, press: Option<Pos2>) -> bool {
    let Some(b) = handles::bounds(f) else { return false };
    let hovering = hits(f, xf, over);
    let (start, down, double) = ctx.input(|i| {
        (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.button_double_clicked(egui::PointerButton::Primary))
    });
    ctx.set_cursor_icon(if hovering || f.contains_key(HELD) { egui::CursorIcon::Grab } else { egui::CursorIcon::Default });
    if !down && press.is_none() {
        f.remove(HELD);
        return true;
    }
    let Some(at) = press else { return true };
    if start {
        let grabbed = nearest(f, b, xf, at).filter(|(_, d)| *d <= GRAB).map(|(i, _)| i);
        if grabbed.is_none() {
            f.remove(PICKED);
        }
        match grabbed {
            // Double-click or Alt-click a Shear point between the ends: remove it (the shared point rule,
            // `hr_fx_handles::removing`).
            Some(i) if (double || handles::removing(ctx)) && command(f) == SHEAR => {
                f.insert(PICKED.into(), json!(i));
                delete_selected(f);
                f.remove(HELD);
                ctx.request_repaint();
                return true;
            }
            Some(i) => {
                f.insert(HELD.into(), json!(i));
                if command(f) == SHEAR {
                    f.insert(PICKED.into(), json!(i));
                }
            }
            None if command(f) == SHEAR && on_line(&shear_line(f, b, xf), at) => {
                let mut pts = shear::points(f);
                if pts.len() < shear::MAX_POINTS {
                    let v = shear_value(b, xf.to_doc(at));
                    pts.push([v[0], photocraft_algo::shear_curve_at(&pts, v[0])]);
                    pts.sort_by(|a, c| a[0].total_cmp(&c[0]));
                    let i = pts.iter().position(|p| (p[0] - v[0]).abs() < 1e-6).unwrap_or(0);
                    shear::store(f, pts);
                    f.insert(HELD.into(), json!(i));
                    f.insert(PICKED.into(), json!(i));
                }
            }
            None => {
                f.remove(HELD);
            }
        }
    }
    let Some(i) = f.get(HELD).and_then(Value::as_u64).map(|i| i as usize) else { return true };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let d = xf.to_doc(at);
    if command(f) == SHEAR {
        let mut pts = shear::points(f);
        pts.sort_by(|a, c| a[0].total_cmp(&c[0]));
        let n = pts.len();
        let Some(p) = pts.get(i).copied() else { return true };
        let v = shear_value(b, d);
        // The top and bottom points stay at the ends; the others stay between their neighbours.
        let t = if i == 0 || i + 1 == n {
            p[0]
        } else {
            let lo = pts.get(i - 1).map_or(0.0, |q| q[0]) + 0.01;
            let hi = pts.get(i + 1).map_or(1.0, |q| q[0]) - 0.01;
            if lo < hi { v[0].clamp(lo, hi) } else { p[0] }
        };
        if let Some(slot) = pts.get_mut(i) {
            *slot = [t, v[1]];
        }
        shear::store(f, pts);
    } else {
        let round = |v: f64, k: f64| (v * k).round() / k;
        match i {
            0 => {
                f.insert("centerX".into(), json!(round(((d[0] - b[0]) / (b[2] - b[0])).clamp(-4.0, 5.0), 10000.0)));
                f.insert("centerY".into(), json!(round(((d[1] - b[1]) / (b[3] - b[1])).clamp(-4.0, 5.0), 10000.0)));
            }
            _ => {
                let (c, _, _) = ellipse(f, b);
                let r = |v: f64| json!(v.abs().clamp(1.0, 30_000.0).round());
                let (rx, ry) = (r(d[0] - c[0]), r(d[1] - c[1]));
                // Shift sizes both axes alike, a circle (`hr_fx_handles::equal_axes`).
                let (key, value) = if i == 1 { ("radiusX", rx) } else { ("radiusY", ry) };
                if handles::equal_axes(ctx) {
                    f.insert("radiusX".into(), value.clone());
                    f.insert("radiusY".into(), value);
                } else {
                    f.insert(key.into(), value);
                }
            }
        }
    }
    ctx.request_repaint();
    true
}

/// Draw the handles over the image.
pub(crate) fn draw(f: &Map<String, Value>, painter: &egui::Painter, xf: &ViewXform) {
    let Some(b) = handles::bounds(f) else { return };
    let held = f.get(HELD).or_else(|| f.get(PICKED)).and_then(Value::as_u64).map(|i| i as usize);
    let (dark, light) = handles::strokes();
    if command(f) == SHEAR {
        let line = shear_line(f, b, xf);
        painter.add(egui::Shape::line(line.clone(), dark));
        painter.add(egui::Shape::line(line, light));
    } else {
        let (c, rx, ry) = ellipse(f, b);
        let ring: Vec<Pos2> = (0..=72)
            .map(|k| {
                let a = f64::from(k) / 72.0 * std::f64::consts::TAU;
                handles::screen(xf, [c[0] + rx * a.cos(), c[1] + ry * a.sin()])
            })
            .collect();
        painter.add(egui::Shape::line(ring.clone(), dark));
        painter.add(egui::Shape::line(ring, light));
    }
    for (i, p) in spots(f, b).iter().enumerate() {
        handles::dot(painter, handles::screen(xf, *p), held == Some(i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A centred distortion's edge handles sit on its ellipse, and dragging one sizes that axis.
    #[test]
    fn twirl_edge_handles_sit_on_its_ellipse() {
        let mut f = Map::new();
        f.insert("__command".into(), json!("filter.distort.twirl"));
        f.insert("centerX".into(), json!(0.25));
        f.insert("centerY".into(), json!(0.5));
        f.insert("radiusX".into(), json!(40.0));
        f.insert("radiusY".into(), json!(20.0));
        let s = spots(&f, [0.0, 0.0, 400.0, 200.0]);
        assert_eq!(s.len(), 3);
        assert!((s[1][0] - 140.0).abs() < 1e-6 && (s[2][1] - 120.0).abs() < 1e-6, "{s:?}");
    }

    /// Shear's on-image points map back to the values the curve stores.
    #[test]
    fn shear_points_round_trip() {
        let b = [100.0, 0.0, 500.0, 300.0];
        let p = [0.4f32, -0.5f32];
        let back = shear_value(b, shear_point(b, p));
        assert!((back[0] - p[0]).abs() < 1e-5 && (back[1] - p[1]).abs() < 1e-5, "{back:?}");
    }
}
