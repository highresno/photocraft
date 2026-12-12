//! fork(live-effects): on-image handles for a live effect's points (UPSTREAM.md › Live Effects).
//!
//! While an effect's settings window is open, the points its settings place on the image get a
//! handle there: Radial Blur's and Lens Flare's centre, Lighting Effects' light and target, and
//! Path Blur's start and end. Drag a handle to move it; a press away from every handle moves the
//! nearest one there. The numeric fields stay in the window and follow along. Blur Gallery
//! filters use their own pins (`blur_pins`).

use egui::{Pos2, Stroke};
use serde_json::{Map, Value, json};

use crate::canvas::ViewXform;

/// The point pairs a filter's params can hold, as fractions of the filter's bounds.
const PAIRS: [(&str, &str); 5] = [("centerX", "centerY"), ("lightX", "lightY"), ("targetX", "targetY"), ("startX", "startY"), ("endX", "endY")];
/// Pairs joined by a line (from, to).
const LINES: [(usize, usize); 2] = [(1, 2), (3, 4)];
/// Screen radius (points) of a handle, and how near a press must be to grab one.
const DOT: f32 = 6.0;
const GRAB: f32 = 12.0;

/// The handles `fields` has: (index into [`PAIRS`], x, y).
fn points(fields: &Map<String, Value>) -> Vec<(usize, f64, f64)> {
    if crate::blur_pins::owns(fields) {
        return Vec::new();
    }
    let num = |k: &str| fields.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    PAIRS.iter().enumerate().filter_map(|(i, (x, y))| Some((i, num(x)?, num(y)?))).collect()
}

/// Whether `fields` has a point to place on the image.
pub(crate) fn owns(fields: &Map<String, Value>) -> bool {
    !points(fields).is_empty() && bounds(fields).is_some()
}

fn bounds(fields: &Map<String, Value>) -> Option<[f64; 4]> {
    let b = fields.get("__bounds")?.as_array()?;
    let v = |i: usize| b.get(i).and_then(Value::as_f64);
    let r = [v(0)?, v(1)?, v(2)?, v(3)?];
    (r[2] > r[0] && r[3] > r[1]).then_some(r)
}

fn to_doc(b: [f64; 4], x: f64, y: f64) -> [f64; 2] {
    [b[0] + x * (b[2] - b[0]), b[1] + y * (b[3] - b[1])]
}

fn screen(xf: &ViewXform, d: [f64; 2]) -> Pos2 {
    xf.to_screen(d[0] as f32, d[1] as f32)
}

/// The pointer on the free image: `over` is where it is, `press` where the primary button is
/// held. Returns whether the handles took it.
pub(crate) fn canvas_on(f: &mut Map<String, Value>, ctx: &egui::Context, xf: &ViewXform, over: Pos2, press: Option<Pos2>) -> bool {
    let Some(b) = bounds(f) else { return false };
    let pts = points(f);
    if pts.is_empty() {
        return false;
    }
    let nearest = |at: Pos2| pts.iter().map(|(i, x, y)| (*i, screen(xf, to_doc(b, *x, *y)).distance(at))).min_by(|a, c| a.1.total_cmp(&c.1));
    let hovering = nearest(over).is_some_and(|(_, d)| d <= GRAB);
    ctx.set_cursor_icon(if hovering { egui::CursorIcon::Grab } else { egui::CursorIcon::Crosshair });
    let (start, down) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    if !down && press.is_none() {
        f.remove("__hrHandle");
        return true;
    }
    let Some(at) = press else { return true };
    if start {
        // A press on a handle grabs it; anywhere else moves the nearest handle there.
        let Some((i, _)) = nearest(at) else { return true };
        f.insert("__hrHandle".into(), json!(i));
    }
    let Some(i) = f.get("__hrHandle").and_then(Value::as_u64).map(|i| i as usize) else { return true };
    let Some((kx, ky)) = PAIRS.get(i) else { return true };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let d = xf.to_doc(at);
    let fx = ((d[0] - b[0]) / (b[2] - b[0])).clamp(0.0, 1.0);
    let fy = ((d[1] - b[1]) / (b[3] - b[1])).clamp(0.0, 1.0);
    // Two decimals, as the numeric fields show them.
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    f.insert((*kx).into(), json!(round(fx)));
    f.insert((*ky).into(), json!(round(fy)));
    ctx.request_repaint();
    true
}

/// fork(live-effects): the one look of on-image effect handles, shared with Lens Flare (`hr_flare_pins`):
/// (dark outline, light line), from `hr_tokens::handle`.
pub(crate) fn strokes() -> (Stroke, Stroke) {
    use crate::hr_tokens::handle;
    (Stroke::new(handle::SHADOW_WIDTH, handle::SHADOW), Stroke::new(handle::LINE_WIDTH, handle::LINE))
}

/// A handle line from `a` to `b`: the light line over its dark outline.
pub(crate) fn segment(painter: &egui::Painter, a: Pos2, b: Pos2) {
    let (dark, light) = strokes();
    painter.line_segment([a, b], dark);
    painter.line_segment([a, b], light);
}

/// A handle ring of radius `r` round `c`.
pub(crate) fn ring(painter: &egui::Painter, c: Pos2, r: f32) {
    let (dark, light) = strokes();
    painter.circle_stroke(c, r, dark);
    painter.circle_stroke(c, r, light);
}

/// Draw the handles over the image.
pub(crate) fn draw(fields: &Map<String, Value>, painter: &egui::Painter, xf: &ViewXform) {
    let Some(b) = bounds(fields) else { return };
    let pts = points(fields);
    let at = |i: usize| pts.iter().find(|p| p.0 == i).map(|(_, x, y)| screen(xf, to_doc(b, *x, *y)));
    let (_, light) = strokes();
    for (from, to) in LINES {
        if let (Some(a), Some(c)) = (at(from), at(to)) {
            segment(painter, a, c);
            // An arrow head at the end it points to.
            let dir = (c - a).normalized();
            if dir.length() > 0.5 {
                let n = egui::vec2(-dir.y, dir.x);
                let tip = c - dir * DOT;
                for side in [n, -n] {
                    segment(painter, tip, tip - dir * 9.0 + side * 5.0);
                }
            }
        }
    }
    let held = fields.get("__hrHandle").and_then(Value::as_u64).map(|i| i as usize);
    for (i, _, _) in &pts {
        let Some(c) = at(*i) else { continue };
        ring(painter, c, DOT);
        if held == Some(*i) {
            painter.circle_filled(c, DOT - 2.5, crate::hr_tokens::handle::LINE);
        }
        // A small cross marks the exact point.
        for d in [egui::vec2(DOT + 4.0, 0.0), egui::vec2(0.0, DOT + 4.0)] {
            painter.line_segment([c - d, c - d * 0.55], light);
            painter.line_segment([c + d * 0.55, c + d], light);
        }
    }
}
