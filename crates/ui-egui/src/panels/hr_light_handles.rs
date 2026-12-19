//! fork(pixel-effects): on-image handles of Light Leak, Bokeh and Dust (UPSTREAM.md › Light Leak, Bokeh and
//! Dust). They show whenever the effect is selected in Layers, like the Blur's, and with its
//! settings window open.
//!
//! - Light Leak: a dot at each leak's centre (press to select it, drag to move it, Alt-click to
//!   remove it); the selected leak also shows its ring with a dot on it (drag round to turn it, in
//!   or out to size it). A press away from every leak adds one there (Magnus 2026-12-19), with
//!   the selected leak's look; Delete removes the selected leak (the shared point rule,
//!   `hr_fx_handles::POINT_REACH`). Leaks are kept by `hr_light_ui`.
//! - Bokeh and Dust: the area the marks gather in: its centre, and a dot on its rim to grow or
//!   shrink it (out to the whole picture).
//!
//! Drawn and dragged with the shared handle look and metrics of `hr_fx_handles`.

use egui::Pos2;
use photocraft_engine::hr_light_cmds::{BOKEH, DUST, LIGHT_LEAK};
use serde_json::{Map, Value, json};

use super::hr_fx_handles::{self as handles, GRAB, POINT_REACH};
use super::hr_light_ui as leaks;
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

/// Remembers the dragged handle between frames ([`code`]).
const HELD: &str = "__hrLightHandle";

/// Where on a leak's centre dot the press took it (document pixels from the centre), so a press
/// that only selects a leak doesn't move it.
const OFFSET: &str = "__hrLightOffset";

/// A part as a number, to keep in the fields.
fn code(p: Part) -> u64 {
    match p {
        Part::Centre(i) => i as u64 * 2,
        Part::Tip(i) => i as u64 * 2 + 1,
        Part::AreaCentre => 1000,
        Part::AreaRim => 1001,
    }
}

fn held(f: &Map<String, Value>) -> Option<Part> {
    let c = f.get(HELD).and_then(Value::as_u64)?;
    Some(match c {
        1000 => Part::AreaCentre,
        1001 => Part::AreaRim,
        c if c % 2 == 0 => Part::Centre(usize::try_from(c / 2).ok()?),
        c => Part::Tip(usize::try_from(c / 2).ok()?),
    })
}

/// How near a press must be to take a handle: the shared point rule for Light Leak's leaks.
fn reach(f: &Map<String, Value>) -> f32 {
    if command(f) == LIGHT_LEAK { POINT_REACH } else { GRAB }
}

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
        let sel = leaks::selected(f) + 1;
        for i in 1..=leaks::count(f) {
            let c = handles::to_doc(b, num(f, &format!("x{i}"), 0.5), num(f, &format!("y{i}"), 0.5));
            out.push((Part::Centre(i), c, None));
        }
        // The selected leak's ring last, so its dot wins a tie with a centre under it.
        let c = handles::to_doc(b, num(f, &format!("x{sel}"), 0.5), num(f, &format!("y{sel}"), 0.5));
        let r = num(f, &format!("size{sel}"), 30.0) / 100.0 * short(b);
        let a = num(f, &format!("angle{sel}"), 0.0).to_radians();
        out.push((Part::Tip(sel), [c[0] + r * a.cos(), c[1] + r * a.sin()], Some((c, r))));
    } else {
        let c = handles::to_doc(b, num(f, "centerX", 0.5), num(f, "centerY", 0.5));
        let r = num(f, "spread", 100.0).clamp(0.0, 100.0) / 100.0 * half_diag(b);
        out.push((Part::AreaCentre, c, None));
        out.push((Part::AreaRim, [c[0] + r, c[1]], Some((c, r))));
    }
    out
}

fn nearest(f: &Map<String, Value>, b: [f64; 4], xf: &ViewXform, at: Pos2) -> Option<(Part, f32)> {
    parts(f, b).iter().map(|p| (p.0, handles::screen(xf, p.1).distance(at))).min_by(|a, c| a.1.total_cmp(&c.1))
}

/// Whether a press at screen point `at` adds a leak: Light Leak, on the picture, away from every
/// handle, and room for one more.
fn adds_at(f: &Map<String, Value>, b: [f64; 4], xf: &ViewXform, at: Pos2) -> bool {
    let d = xf.to_doc(at);
    command(f) == LIGHT_LEAK
        && leaks::count(f) < photocraft_engine::hr_light_cmds::MAX_LIGHT_LEAKS
        && (b[0]..=b[2]).contains(&d[0])
        && (b[1]..=b[3]).contains(&d[1])
        && nearest(f, b, xf, at).is_none_or(|(_, dist)| dist > POINT_REACH)
}

/// Whether screen point `at` is on a handle, or where a press adds a leak.
pub(crate) fn hits(f: &Map<String, Value>, xf: &ViewXform, at: Pos2) -> bool {
    handles::bounds(f).is_some_and(|b| nearest(f, b, xf, at).is_some_and(|(_, d)| d <= reach(f)) || adds_at(f, b, xf, at))
}

/// fork(pixel-effects): whether Delete is for a leak: Light Leak with more than one (the last one
/// stays, so Delete then goes to the effect).
pub(crate) fn point_selected(f: &Map<String, Value>) -> bool {
    command(f) == LIGHT_LEAK && leaks::count(f) > 1
}

/// Remove the selected leak (Delete or Backspace).
pub(crate) fn delete_selected(f: &mut Map<String, Value>) -> bool {
    point_selected(f) && leaks::remove(f, leaks::selected(f))
}

/// The pointer on the image (see `hr_fx_handles::canvas_on`). A press grabs the handle under it;
/// elsewhere on the picture it adds a leak (Light Leak), else leaves the effect alone.
pub(crate) fn canvas_on(f: &mut Map<String, Value>, ctx: &egui::Context, xf: &ViewXform, over: Pos2, press: Option<Pos2>) -> bool {
    let Some(b) = handles::bounds(f) else { return false };
    let hovering = nearest(f, b, xf, over).is_some_and(|(_, d)| d <= reach(f));
    let (start, down) = ctx.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down()));
    ctx.set_cursor_icon(if hovering || f.contains_key(HELD) {
        egui::CursorIcon::Grab
    } else if adds_at(f, b, xf, over) {
        egui::CursorIcon::Crosshair
    } else {
        egui::CursorIcon::Default
    });
    if !down && press.is_none() {
        f.remove(HELD);
        f.remove(OFFSET);
        return true;
    }
    let Some(at) = press else { return true };
    if start {
        let d = xf.to_doc(at);
        match nearest(f, b, xf, at).filter(|(_, d)| *d <= reach(f)) {
            Some((Part::Centre(i), _)) if handles::removing(ctx) => {
                leaks::remove(f, i - 1);
                f.remove(HELD);
                ctx.request_repaint();
                return true;
            }
            Some((part, _)) => {
                if let Part::Centre(i) | Part::Tip(i) = part {
                    leaks::select(f, i - 1);
                }
                let c = parts(f, b).iter().find(|p| p.0 == part).map_or(d, |p| p.1);
                f.insert(OFFSET.into(), json!([d[0] - c[0], d[1] - c[1]]));
                f.insert(HELD.into(), json!(code(part)));
            }
            None if adds_at(f, b, xf, at) => {
                let frac = |v: f64, lo: f64, hi: f64| ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
                if leaks::add(f, frac(d[0], b[0], b[2]), frac(d[1], b[1], b[3])) {
                    f.insert(OFFSET.into(), json!([0.0, 0.0]));
                    f.insert(HELD.into(), json!(code(Part::Centre(leaks::count(f)))));
                }
                ctx.request_repaint();
            }
            None => {
                f.remove(HELD);
            }
        }
    }
    let Some(part) = held(f) else { return true };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let d = xf.to_doc(at);
    let off = |k: usize| f.get(OFFSET).and_then(|o| o.get(k)).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.0);
    let d = [d[0] - off(0), d[1] - off(1)];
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

/// Draw the handles over the image.
pub(crate) fn draw(f: &Map<String, Value>, painter: &egui::Painter, xf: &ViewXform) {
    let Some(b) = handles::bounds(f) else { return };
    let held = held(f);
    // The selected leak's dot is filled, as a selected pin's.
    let sel = (command(f) == LIGHT_LEAK).then(|| Part::Centre(leaks::selected(f) + 1));
    for (part, at, circle) in parts(f, b) {
        let p = handles::screen(xf, at);
        if let Some((c, r)) = circle {
            let c = handles::screen(xf, c);
            handles::ring(painter, c, (r * f64::from(xf.zoom)) as f32);
            handles::segment(painter, c, p);
        }
        handles::dot(painter, p, held == Some(part) || sel == Some(part));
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
        // Two centres and the selected (first) leak's ring.
        assert_eq!(p.len(), 3);
        // 25 % of the shorter side (200) below the centre.
        assert!((p[2].1[0] - 200.0).abs() < 1e-6 && (p[2].1[1] - 150.0).abs() < 1e-6, "{:?}", p[2]);
    }

    #[test]
    fn delete_keeps_the_last_leak() {
        let mut f = Map::new();
        f.insert("__command".into(), json!(LIGHT_LEAK));
        f.insert("leaks".into(), json!(2));
        assert!(delete_selected(&mut f));
        assert_eq!(f["leaks"], json!(1));
        assert!(!point_selected(&f) && !delete_selected(&mut f));
    }

    #[test]
    fn a_held_part_survives_the_fields() {
        for p in [Part::Centre(3), Part::Tip(16), Part::AreaCentre, Part::AreaRim] {
            let mut f = Map::new();
            f.insert(HELD.into(), json!(code(p)));
            assert_eq!(held(&f), Some(p));
        }
    }
}
