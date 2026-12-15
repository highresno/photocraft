//! fork(vector-effects): on-image handles for vector effects whose settings are a place (UPSTREAM.md ›
//! Effect fixes from the 2026-12-15 rating): Twist's centre, and Repeat's circle (Radial), whose
//! handle sits at the circle's middle and sets the radius as it is dragged up or down. Shown while
//! the effect is open in Properties; Lattice Warp and Symmetry have their own handles.

use std::sync::{Mutex, PoisonError};

use egui::Pos2;
use photocraft_doc::LayerId;
use photocraft_engine::cmd::hr_vector_fx::more;
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;

/// What a handle sets.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    TwistCentre,
    RepeatRadius,
}

/// The handle shown: (layer, stage index, kind, where it is in the document, the effect's params).
type Shown = (LayerId, usize, Kind, [f64; 2], Value);
static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// The drag: where the handle started and where the pointer is.
static GRAB: Mutex<Option<([f64; 2], [f64; 2], [f64; 2])>> = Mutex::new(None);

fn shown() -> std::sync::MutexGuard<'static, Option<Shown>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}
fn grab() -> std::sync::MutexGuard<'static, Option<([f64; 2], [f64; 2], [f64; 2])>> {
    GRAB.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The middle of the shapes a Vector layer (or shape) draws, document px.
fn middle(app: &PhotocraftApp, layer: LayerId) -> Option<[f64; 2]> {
    let st = app.session.active()?;
    let b = photocraft_compose::layer_bounds(st.doc.layer(layer)?, st.doc.bounds());
    (!b.is_empty()).then(|| [f64::from(b.x0 + b.x1) / 2.0, f64::from(b.y0 + b.y1) / 2.0])
}

/// The handle of the effect open in Properties, if it has one.
fn pick(app: &PhotocraftApp, ctx: &egui::Context) -> Option<Shown> {
    let (layer, index) = crate::panels::hr_fx_props::selected_filter(ctx)?;
    let st = app.session.active()?;
    let l = st.doc.layer(LayerId(layer))?;
    let f = l.effects.live.as_deref()?.smart_filters.get(index)?;
    if !f.visible {
        return None;
    }
    let p = f.params.clone();
    match f.command.as_str() {
        more::TWIST => {
            let at = p.get("center").and_then(Value::as_array).and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]));
            let at = at.or_else(|| middle(app, LayerId(layer)))?;
            Some((LayerId(layer), index, Kind::TwistCentre, at, p))
        }
        more::REPEAT if p.get("mode").and_then(Value::as_str).is_none_or(|m| m == "radial") => {
            let c = p.get("center").and_then(Value::as_array).and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))?;
            let r = p.get("radius").and_then(Value::as_f64).unwrap_or(100.0);
            Some((LayerId(layer), index, Kind::RepeatRadius, [c[0], c[1] + r], p))
        }
        _ => None,
    }
}

/// The params after the handle moved to `at`.
fn moved(kind: Kind, params: &Value, at: [f64; 2]) -> Value {
    let round = |v: f64| (v * 10.0).round() / 10.0;
    match kind {
        Kind::TwistCentre => json!({"center": [round(at[0]), round(at[1])]}),
        Kind::RepeatRadius => {
            let cy = params.get("center").and_then(|c| c.get(1)).and_then(Value::as_f64).unwrap_or(at[1]);
            json!({"radius": round((at[1] - cy).max(0.0))})
        }
    }
}

/// Canvas pointer events: true when a handle took the event.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent) -> bool {
    let Some((layer, index, kind, at, params)) = shown().clone() else {
        *grab() = None;
        return false;
    };
    let z = f64::from(app.point_zoom().max(0.01));
    let (x, y) = match ev {
        ToolEvent::Down { x, y, .. } | ToolEvent::Move { x, y, .. } | ToolEvent::Up { x, y, .. } => (x, y),
    };
    let mut g = grab();
    match ev {
        ToolEvent::Down { .. } => {
            if (at[0] - x).hypot(at[1] - y) * z > 9.0 {
                return false;
            }
            *g = Some((at, [x, y], [x, y]));
            true
        }
        ToolEvent::Move { .. } | ToolEvent::Up { .. } => {
            let Some((start, from, _)) = *g else { return false };
            let to = [start[0] + x - from[0], start[1] + y - from[1]];
            *g = if matches!(ev, ToolEvent::Up { .. }) { None } else { Some((start, from, [x, y])) };
            drop(g);
            let key = format!("hr-vector-fx-point:{index}:{:.2}:{:.2}", from[0], from[1]);
            let r = app.run("layer.smartFilter.setParams", json!({"layer": layer.0, "index": index, "params": moved(kind, &params, to), "coalesce": key}));
            if let Err(e) = r {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            true
        }
    }
}

/// The handle over the image.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2) {
    let picked = pick(app, painter.ctx());
    *shown() = picked.clone();
    let Some((_, _, kind, at, params)) = picked else { return };
    let c = to_scr(at);
    if kind == Kind::RepeatRadius
        && let Some(top) = params.get("center").and_then(Value::as_array).and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
    {
        let t = to_scr(top);
        crate::panels::hr_fx_handles::segment(painter, c, t);
        crate::panels::hr_fx_handles::ring(painter, c, c.distance(t));
    }
    crate::panels::hr_fx_handles::ring(painter, c, 6.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_repeat_handle_sets_the_radius_from_the_original() {
        let p = json!({"center": [100.0, 50.0], "radius": 30.0});
        assert_eq!(moved(Kind::RepeatRadius, &p, [140.0, 130.0]), json!({"radius": 80.0}));
        assert_eq!(moved(Kind::RepeatRadius, &p, [100.0, 10.0]), json!({"radius": 0.0}), "never negative");
        assert_eq!(moved(Kind::TwistCentre, &p, [1.04, 2.0]), json!({"center": [1.0, 2.0]}));
    }
}
