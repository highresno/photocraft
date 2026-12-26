//! fork(live-effects): on-image handles for a live effect's points (UPSTREAM.md › Live Effects).
//!
//! While an effect's settings window is open, the points its settings place on the image get a
//! handle there: Radial Blur's and Lens Flare's centre, Lighting Effects' light and target, and
//! Path Blur's start and end, Progressive Blur's start and end, Motion Blur's arrow, Vignette's
//! centre and size. Drag a handle to move it; a press away from every handle moves the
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
pub(crate) const DOT: f32 = 6.0;
pub(crate) const GRAB: f32 = 12.0;

/// The handles `fields` has: (index into [`PAIRS`], x, y).
fn points(fields: &Map<String, Value>) -> Vec<(usize, f64, f64)> {
    // fork(pixel-effects): Light Leak, Bokeh and Dust place their own (UPSTREAM.md › Light Leak, Bokeh and Dust)
    if crate::blur_pins::owns(fields) || super::hr_light_handles::owns(fields) || super::hr_film_ui::no_handles(fields) {
        return Vec::new();
    }
    let num = |k: &str| fields.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    if let Some([s, e]) = progressive_points(fields).or_else(|| motion_points(fields)) {
        return vec![(3, s[0], s[1]), (4, e[0], e[1])];
    }
    if let Some([c, e]) = vignette_points(fields) {
        return vec![(0, c[0], c[1]), (4, e[0], e[1])];
    }
    if let Some(y) = super::hr_film_ui::vhs_band(fields) {
        return vec![(0, 0.5, y)]; // fork(pixel-effects): VHS's first tracking band (UPSTREAM.md › Camera and retro effects)
    }
    PAIRS.iter().enumerate().filter_map(|(i, (x, y))| Some((i, num(x)?, num(y)?))).collect()
}

/// fork(pixel-effects): the handles a press can take: Motion Blur's start is fixed in the middle and only
/// drawn for reference, so its tip is easy to grab near it (Magnus 2026-12-19).
fn grabbable(fields: &Map<String, Value>) -> Vec<(usize, f64, f64)> {
    let fixed = motion_points(fields).is_some();
    points(fields).into_iter().filter(|(i, ..)| !(fixed && *i == 3)).collect()
}

/// fork(pixel-effects): whether screen point `at` is on one of `fields`' handles (a selected Blur's handles take
/// the pointer only there, `hr_blur_ui`).
pub(crate) fn hits(fields: &Map<String, Value>, xf: &ViewXform, at: Pos2) -> bool {
    if super::hr_warp_handles::owns(fields) {
        return false; // fork(pixel-effects): asked with the context (`hits_in`), UPSTREAM.md › Puppet and Perspective Warp effects
    }
    if super::hr_extrude_ui::owns(fields) {
        return super::hr_extrude_ui::hits(fields, xf, at); // fork(pixel-effects): UPSTREAM.md › Extrude
    }
    if super::hr_distort_handles::owns(fields) {
        return super::hr_distort_handles::hits(fields, xf, at); // fork(pixel-effects): UPSTREAM.md › Distort effects
    }
    if super::hr_light_handles::owns(fields) {
        return super::hr_light_handles::hits(fields, xf, at); // fork(pixel-effects): UPSTREAM.md › Light Leak, Bokeh and Dust
    }
    let Some(b) = bounds(fields) else { return false };
    grabbable(fields).iter().any(|(_, x, y)| screen(xf, to_doc(b, *x, *y)).distance(at) <= GRAB)
}

/// Whether `fields` has a point to place on the image.
pub(crate) fn owns(fields: &Map<String, Value>) -> bool {
    super::hr_warp_handles::owns(fields) // fork(pixel-effects): UPSTREAM.md › Puppet and Perspective Warp effects
        || super::hr_extrude_ui::owns(fields) // fork(pixel-effects): UPSTREAM.md › Extrude
        || super::hr_light_handles::owns(fields) || super::hr_distort_handles::owns(fields) || (!points(fields).is_empty() && bounds(fields).is_some())
}

pub(crate) fn bounds(fields: &Map<String, Value>) -> Option<[f64; 4]> {
    let b = fields.get("__bounds")?.as_array()?;
    let v = |i: usize| b.get(i).and_then(Value::as_f64);
    let r = [v(0)?, v(1)?, v(2)?, v(3)?];
    (r[2] > r[0] && r[3] > r[1]).then_some(r)
}

pub(crate) fn to_doc(b: [f64; 4], x: f64, y: f64) -> [f64; 2] {
    [b[0] + x * (b[2] - b[0]), b[1] + y * (b[3] - b[1])]
}

pub(crate) fn screen(xf: &ViewXform, d: [f64; 2]) -> Pos2 {
    xf.to_screen(d[0] as f32, d[1] as f32)
}

/// The pointer on the free image: `over` is where it is, `press` where the primary button is
/// held. Returns whether the handles took it.
pub(crate) fn canvas_on(f: &mut Map<String, Value>, ctx: &egui::Context, xf: &ViewXform, over: Pos2, press: Option<Pos2>) -> bool {
    if super::hr_light_handles::owns(f) {
        return super::hr_light_handles::canvas_on(f, ctx, xf, over, press); // fork(pixel-effects): UPSTREAM.md › Light Leak, Bokeh and Dust
    }
    if super::hr_extrude_ui::owns(f) {
        return super::hr_extrude_ui::canvas_on(f, ctx, xf, over, press); // fork(pixel-effects): UPSTREAM.md › Extrude
    }
    if super::hr_distort_handles::owns(f) {
        return super::hr_distort_handles::canvas_on(f, ctx, xf, over, press); // fork(pixel-effects): UPSTREAM.md › Distort effects
    }
    if super::hr_warp_handles::owns(f) {
        return super::hr_warp_handles::canvas_on(f, ctx, xf, over, press); // fork(pixel-effects): UPSTREAM.md › Puppet and Perspective Warp effects
    }
    let Some(b) = bounds(f) else { return false };
    let pts = grabbable(f);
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
    if let Some([s, e]) = progressive_points(f) {
        let (s, e) = if i == 3 { ([fx, fy], e) } else { (s, [fx, fy]) };
        set_progressive(f, b, s, e);
        ctx.request_repaint();
        return true;
    }
    if super::hr_film_ui::vhs_band(f).is_some() {
        // fork(pixel-effects): the band only moves up and down.
        f.insert("bandPosition".into(), json!(round(fy)));
        ctx.request_repaint();
        return true;
    }
    if vignette_points(f).is_some() && i == 4 {
        set_vignette(f, b, [fx, fy]);
        ctx.request_repaint();
        return true;
    }
    if let Some([s, _]) = motion_points(f) {
        // The arrow starts in the middle; its tip sets the direction and the length.
        if i == 4 {
            set_motion(f, b, s, [fx, fy]);
            ctx.request_repaint();
        }
        return true;
    }
    f.insert((*kx).into(), json!(round(fx)));
    f.insert((*ky).into(), json!(round(fy)));
    ctx.request_repaint();
    true
}

/// fork(pixel-effects): Progressive Blur keeps a direction and where along it the blur starts and
/// ends (0–100 %); its handles are those two places on the line through the middle of its bounds.
const PROGRESSIVE: &str = "filter.blur.hrProgressiveBlur";

/// The direction's unit vector and its span over `b` (lowest and highest projection).
fn progressive_axis(b: [f64; 4], angle: f64) -> ([f64; 2], f64, f64) {
    let a = angle.to_radians();
    let d = [a.cos(), -a.sin()];
    let proj = |x: f64, y: f64| x * d[0] + y * d[1];
    let c = [proj(b[0], b[1]), proj(b[2], b[1]), proj(b[0], b[3]), proj(b[2], b[3])];
    let lo = c.iter().copied().fold(f64::MAX, f64::min);
    let hi = c.iter().copied().fold(f64::MIN, f64::max);
    (d, lo, (hi - lo).max(1.0))
}

/// Progressive Blur's start and end handles, as fractions of its bounds.
fn progressive_points(f: &Map<String, Value>) -> Option<[[f64; 2]; 2]> {
    if f.get("__command").and_then(Value::as_str) != Some(PROGRESSIVE) {
        return None;
    }
    let b = bounds(f)?;
    let num = |k: &str, d: f64| f.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d);
    // fork(pixel-effects): free Start and End, where they were put (Magnus 2026-12-19).
    let free = |k: &str| f.get(k).and_then(Value::as_f64).filter(|v| v.is_finite());
    if let (Some(sx), Some(sy), Some(ex), Some(ey)) = (free("startX"), free("startY"), free("endX"), free("endY")) {
        return Some([[sx, sy], [ex, ey]]);
    }
    let (d, lo, span) = progressive_axis(b, num("angle", -90.0));
    let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let at_mid = mid[0] * d[0] + mid[1] * d[1];
    let point = |pct: f64| {
        let s = lo + pct.clamp(0.0, 100.0) / 100.0 * span - at_mid;
        let p = [mid[0] + d[0] * s, mid[1] + d[1] * s];
        [(p[0] - b[0]) / (b[2] - b[0]), (p[1] - b[1]) / (b[3] - b[1])]
    };
    Some([point(num("start", 30.0)), point(num("end", 100.0))])
}

/// Progressive Blur's settings from its two handles (fractions of `b`): they are stored as they
/// are, so the one not dragged stays put (Magnus 2026-12-19; before, both sat on a line through
/// the middle, and turning it moved the other).
fn set_progressive(f: &mut Map<String, Value>, b: [f64; 4], s: [f64; 2], e: [f64; 2]) {
    let doc = |p: [f64; 2]| to_doc(b, p[0], p[1]);
    let (ps, pe) = (doc(s), doc(e));
    if (pe[0] - ps[0]).hypot(pe[1] - ps[1]) < 1.0 {
        return;
    }
    let round = |v: f64| (v * 10000.0).round() / 10000.0;
    for (k, v) in [("startX", s[0]), ("startY", s[1]), ("endX", e[0]), ("endY", e[1])] {
        f.insert(k.into(), json!(round(v)));
    }
}

/// fork(pixel-effects): Motion Blur's arrow (UPSTREAM.md › One Blur effect): from the middle of its
/// bounds (the layer's pixels), pointing along its angle, as long as its Blur.
const MOTION: &str = "filter.blur.motionBlur";

fn motion_points(f: &Map<String, Value>) -> Option<[[f64; 2]; 2]> {
    if f.get("__command").and_then(Value::as_str) != Some(MOTION) {
        return None;
    }
    let b = bounds(f)?;
    let num = |k: &str, d: f64| f.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d);
    let (a, len) = (num("angle", 0.0).to_radians(), num("distance", 10.0));
    let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let tip = [mid[0] + a.cos() * len, mid[1] - a.sin() * len];
    let frac = |p: [f64; 2]| [(p[0] - b[0]) / (b[2] - b[0]), (p[1] - b[1]) / (b[3] - b[1])];
    Some([frac(mid), frac(tip)])
}

/// Motion Blur's angle and Blur from its arrow (fractions of `b`).
fn set_motion(f: &mut Map<String, Value>, b: [f64; 4], s: [f64; 2], e: [f64; 2]) {
    let (ps, pe) = (to_doc(b, s[0], s[1]), to_doc(b, e[0], e[1]));
    let (dx, dy) = (pe[0] - ps[0], pe[1] - ps[1]);
    let len = dx.hypot(dy);
    if len < 1.0 {
        return;
    }
    let round = |v: f64| (v * 10.0).round() / 10.0;
    f.insert("angle".into(), json!(round((-dy).atan2(dx).to_degrees())));
    f.insert("distance".into(), json!(round(len.clamp(1.0, 1000.0))));
}

/// fork(pixel-effects): Vignette's handles (UPSTREAM.md › Camera and retro effects): its centre, and a handle
/// on the right of its ellipse where the fall-off is half way; dragging that one sizes it.
const VIGNETTE: &str = photocraft_engine::hr_looks_cmds::VIGNETTE;

/// Vignette's ellipse in document pixels: centre and half-axes where the fall-off is half way.
fn vignette_ellipse(f: &Map<String, Value>) -> Option<([f64; 2], f64, f64)> {
    if f.get("__command").and_then(Value::as_str) != Some(VIGNETTE) {
        return None;
    }
    let b = bounds(f)?;
    let num = |k: &str, d: f64| f.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d);
    let r = photocraft_geom::Rect::new(b[0] as i32, b[1] as i32, b[2] as i32, b[3] as i32);
    let (rx, ry, _) = photocraft_algo::hr_looks::vignette::axes(r, num("roundness", 0.0) as f32);
    let m = f64::from(photocraft_algo::hr_looks::vignette::middle(num("midpoint", 50.0) as f32));
    Some((to_doc(b, num("centerX", 0.5), num("centerY", 0.5)), f64::from(rx) * m, f64::from(ry) * m))
}

fn vignette_points(f: &Map<String, Value>) -> Option<[[f64; 2]; 2]> {
    let (c, rx, _) = vignette_ellipse(f)?;
    let b = bounds(f)?;
    let frac = |p: [f64; 2]| [(p[0] - b[0]) / (b[2] - b[0]), (p[1] - b[1]) / (b[3] - b[1])];
    Some([frac(c), frac([c[0] + rx, c[1]])])
}

/// Vignette's Midpoint from its edge handle dragged to `e` (fractions of `b`).
fn set_vignette(f: &mut Map<String, Value>, b: [f64; 4], e: [f64; 2]) {
    let Some((c, rx, _)) = vignette_ellipse(f) else { return };
    let num = |k: &str, d: f64| f.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d);
    let m = f64::from(photocraft_algo::hr_looks::vignette::middle(num("midpoint", 50.0) as f32));
    let base = rx / m.max(1e-3);
    let at = to_doc(b, e[0], e[1]);
    let want = ((at[0] - c[0]).abs() / base.max(1.0)) as f32;
    let size = photocraft_algo::hr_looks::vignette::size_of(want);
    f.insert("midpoint".into(), json!((f64::from(size) * 10.0).round() / 10.0));
}

/// fork(pixel-effects): the one rule for effects whose points you add on the image (Blur pins, Lens Flare's
/// flares, Shear's curve points; Magnus 2026-12-19): a press within this many screen points of a
/// point takes it (only a press clearly away from every point adds one), Delete or Backspace
/// removes the selected point (never the effect while one is selected), and Alt-click on a point
/// removes it ([`removing`]).
pub(crate) const POINT_REACH: f32 = 26.0;

/// Whether a press on a point removes it: Alt held.
pub(crate) fn removing(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.modifiers.alt)
}

/// fork(pixel-effects): whether a dragged width or height handle of a round effect (Spin and Iris Blur,
/// Twirl, Pinch …) sizes both axes alike, a circle: Shift held, as in Free Transform (Magnus,
/// 2026-12-19). Every ellipse handle asks this one place.
pub(crate) fn equal_axes(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.modifiers.shift)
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
    if super::hr_light_handles::owns(fields) {
        return super::hr_light_handles::draw(fields, painter, xf); // fork(pixel-effects): UPSTREAM.md › Light Leak, Bokeh and Dust
    }
    if super::hr_extrude_ui::owns(fields) {
        return super::hr_extrude_ui::draw(fields, painter, xf); // fork(pixel-effects): UPSTREAM.md › Extrude
    }
    if super::hr_distort_handles::owns(fields) {
        return super::hr_distort_handles::draw(fields, painter, xf); // fork(pixel-effects): UPSTREAM.md › Distort effects
    }
    if super::hr_warp_handles::owns(fields) {
        return super::hr_warp_handles::draw(fields, painter, xf); // fork(pixel-effects): UPSTREAM.md › Puppet and Perspective Warp effects
    }
    let Some(b) = bounds(fields) else { return };
    let pts = points(fields);
    let at = |i: usize| pts.iter().find(|p| p.0 == i).map(|(_, x, y)| screen(xf, to_doc(b, *x, *y)));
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
    // Vignette's ellipse where the fall-off is half way.
    let ellipse = vignette_ellipse(fields).map(|(c, rx, ry)| {
        (0..=64)
            .map(|k| {
                let a = k as f64 / 64.0 * std::f64::consts::TAU;
                [c[0] + rx * a.cos(), c[1] + ry * a.sin()]
            })
            .collect::<Vec<_>>()
    });
    // fork(pixel-effects): Studio Lights' reach (UPSTREAM.md › Light effects review)
    let outline = ellipse.or_else(|| super::hr_studio_lights_outline::outline(fields));
    if let Some(doc_pts) = outline {
        let (dark, light) = strokes();
        let pts: Vec<Pos2> = doc_pts.into_iter().map(|p| screen(xf, p)).collect();
        painter.add(egui::Shape::line(pts.clone(), dark));
        painter.add(egui::Shape::line(pts, light));
    }
    // fork(pixel-effects): VHS's tracking band, a line across the picture.
    if let Some(y) = super::hr_film_ui::vhs_band(fields) {
        segment(painter, screen(xf, to_doc(b, 0.0, y)), screen(xf, to_doc(b, 1.0, y)));
    }
    let held = fields.get("__hrHandle").and_then(Value::as_u64).map(|i| i as usize);
    for (i, _, _) in &pts {
        let Some(c) = at(*i) else { continue };
        dot(painter, c, held == Some(*i));
    }
}

/// A point handle at `c`: a ring with a small cross marking the exact point, filled while held.
pub(crate) fn dot(painter: &egui::Painter, c: Pos2, held: bool) {
    let (_, light) = strokes();
    ring(painter, c, DOT);
    if held {
        painter.circle_filled(c, DOT - 2.5, crate::hr_tokens::handle::LINE);
    }
    for d in [egui::vec2(DOT + 4.0, 0.0), egui::vec2(0.0, DOT + 4.0)] {
        painter.line_segment([c - d, c - d * 0.55], light);
        painter.line_segment([c + d * 0.55, c + d], light);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// fork(pixel-effects): Progressive Blur's handles give back the settings they show.
    #[test]
    fn progressive_handles_round_trip_their_settings() {
        let mut f = Map::new();
        f.insert("__command".into(), json!(PROGRESSIVE));
        f.insert("__bounds".into(), json!([0.0, 0.0, 400.0, 200.0]));
        f.insert("angle".into(), json!(-90.0));
        f.insert("start".into(), json!(30.0));
        f.insert("end".into(), json!(80.0));
        let [s, e] = progressive_points(&f).unwrap();
        assert!(e[1] > s[1], "blur grows downward: {s:?} {e:?}");
        set_progressive(&mut f, [0.0, 0.0, 400.0, 200.0], s, e);
        for (k, v) in [("angle", -90.0), ("start", 30.0), ("end", 80.0)] {
            assert!((f[k].as_f64().unwrap() - v).abs() < 0.2, "{k}: {}", f[k]);
        }
    }

    /// fork(pixel-effects): Motion Blur's arrow gives back the angle and Blur it shows.
    #[test]
    fn motion_arrow_round_trips_its_settings() {
        let b = [0.0, 0.0, 400.0, 200.0];
        let mut f = Map::new();
        f.insert("__command".into(), json!(MOTION));
        f.insert("__bounds".into(), json!(b));
        f.insert("angle".into(), json!(30.0));
        f.insert("distance".into(), json!(50.0));
        let [s, e] = motion_points(&f).unwrap();
        assert!(e[0] > s[0] && e[1] < s[1], "30° points up and right: {s:?} {e:?}");
        f.insert("angle".into(), json!(0.0));
        set_motion(&mut f, b, s, e);
        for (k, v) in [("angle", 30.0), ("distance", 50.0)] {
            assert!((f[k].as_f64().unwrap() - v).abs() < 0.2, "{k}: {}", f[k]);
        }
    }
}
