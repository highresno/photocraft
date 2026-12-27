//! fork(pixel-effects): live distortions are centred on their layer, not the canvas (UPSTREAM.md › Effect
//! centres follow the layer). Twirl, Pinch, Spherize, ZigZag and Polar Coordinates work inside an
//! ellipse around `centerX`/`centerY` (fractions of the layer's artboard, so the on-image handle
//! and the follow-the-layer code pick them up) with half-axes `radiusX`/`radiusY` in pixels; Radial
//! Blur already had a centre. A stage that has never been placed (a new effect from Search or
//! automation, or one saved before this change) is placed once on its layer's content box and
//! marked with [`MARK`].

use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartFilter};
use photocraft_geom::Rect;
use serde_json::{Value, json};

/// The live effects that have a centre on the image.
pub(crate) const CENTRED: [&str; 6] =
    ["filter.distort.twirl", "filter.distort.pinch", "filter.distort.spherize", "filter.distort.zigZag", "filter.distort.polarCoordinates", "filter.blur.radialBlur"];

/// Marks a stage whose centre has been placed on its layer.
pub(crate) const MARK: &str = "__hrCentre";

/// Largest half-axis, in pixels.
const MAX_RADIUS: f64 = 30_000.0;

/// Whether a new `command` effect is placed on its layer: a centre, or Extrude's depth and
/// vanishing point (UPSTREAM.md › Extrude).
fn is_placed(command: &str) -> bool {
    CENTRED.contains(&command) || command == crate::hr_extrude_cmds::EXTRUDE
}

/// Whether `command` works inside an ellipse around its centre (all but Radial Blur, which blurs
/// the whole layer around its centre).
pub fn is_centred(command: &str) -> bool {
    has_area(command)
}

fn has_area(command: &str) -> bool {
    CENTRED.contains(&command) && command != "filter.blur.radialBlur"
}

fn num(p: &Value, k: &str) -> Option<f64> {
    p.get(k).and_then(Value::as_f64).filter(|v| v.is_finite())
}

/// The reference area live stage `f` works in on artboard `board`: the box of its ellipse for the
/// centred distortions, else the board itself.
pub(crate) fn bounds_for(f: &SmartFilter, board: Rect) -> Rect {
    if !has_area(&f.command) {
        return board;
    }
    let p = &f.params;
    let (Some(cx), Some(cy), Some(rx), Some(ry)) = (num(p, "centerX"), num(p, "centerY"), num(p, "radiusX"), num(p, "radiusY")) else { return board };
    let (rx, ry) = (rx.clamp(1.0, MAX_RADIUS), ry.clamp(1.0, MAX_RADIUS));
    let x = f64::from(board.x0) + cx.clamp(-4.0, 5.0) * f64::from(board.width());
    let y = f64::from(board.y0) + cy.clamp(-4.0, 5.0) * f64::from(board.height());
    let i = |v: f64| v.clamp(f64::from(i32::MIN / 4), f64::from(i32::MAX / 4)) as i32;
    let r = Rect::new(i((x - rx).floor()), i((y - ry).floor()), i((x + rx).ceil()), i((y + ry).ceil()));
    if r.is_empty() { board } else { r }
}

/// Place stage `f` once on its layer: centre on `content` (the layer's content box; `board` when
/// it has none), half-axes half its size. An old Radial Blur keeps a centre that was moved off the
/// default. Returns whether `f` changed.
pub(crate) fn settle(f: &mut SmartFilter, board: Rect, content: Rect) -> bool {
    if !is_placed(&f.command) || f.params.get(MARK).is_some() {
        return false;
    }
    if !f.params.is_object() {
        f.params = json!({});
    }
    if f.command == crate::hr_extrude_cmds::EXTRUDE
        && let Some(o) = f.params.as_object_mut()
    {
        crate::hr_extrude_cmds::settle(o, board, content);
        o.insert(MARK.into(), json!(1));
        return true;
    }
    let area = if content.is_empty() { board } else { content };
    let (bw, bh) = (f64::from(board.width().max(1)), f64::from(board.height().max(1)));
    let cx = (f64::from(area.x0) + f64::from(area.width()) / 2.0 - f64::from(board.x0)) / bw;
    let cy = (f64::from(area.y0) + f64::from(area.height()) / 2.0 - f64::from(board.y0)) / bh;
    let round = |v: f64| (v * 10000.0).round() / 10000.0;
    let Some(o) = f.params.as_object_mut() else { return false };
    let at_default = |o: &serde_json::Map<String, Value>| {
        let near = |k: &str| o.get(k).and_then(Value::as_f64).is_none_or(|v| (v - 0.5).abs() < 1e-9);
        near("centerX") && near("centerY")
    };
    if at_default(o) {
        o.insert("centerX".into(), json!(round(cx)));
        o.insert("centerY".into(), json!(round(cy)));
    }
    if has_area(&f.command) {
        for (k, half) in [("radiusX", f64::from(area.width()) / 2.0), ("radiusY", f64::from(area.height()) / 2.0)] {
            if o.get(k).and_then(Value::as_f64).is_none() {
                o.insert(k.into(), json!(half.clamp(1.0, MAX_RADIUS).round()));
            }
        }
    }
    o.insert(MARK.into(), json!(1));
    true
}

/// The box a layer's centred effects are placed on: its content (an Adjustment Layer: its board).
fn content(doc: &Document, l: &Layer) -> Rect {
    match &l.content {
        LayerContent::Smart(sm) if crate::fx_layer_cmds::is_effect(sm) => crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id),
        // A Vector layer: the box of the shapes it draws.
        _ if crate::hr_vector_layer::is_vector_layer(l) => photocraft_compose::layer_bounds(l, doc.bounds()),
        _ => photocraft_doc::hr_pose::content_box(l),
    }
}

/// Place every unplaced centred stage of `doc` (see [`settle`]). Cheap when there are none.
pub(crate) fn settle_all(doc: &mut Document) {
    let todo: Vec<(LayerId, Rect, Rect)> = doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| l.filter_stack().is_some_and(|sm| sm.smart_filters.iter().any(|f| is_placed(&f.command) && f.params.get(MARK).is_none())))
        .map(|(_, _, l)| (l.id, crate::artboard_cmds::hr_canvas::layer_rect(doc, l.id), content(doc, l)))
        .collect();
    for (id, board, area) in todo {
        if let Some(sm) = doc.layer_mut(id).and_then(Layer::filter_stack_mut) {
            for f in &mut sm.smart_filters {
                settle(f, board, area);
            }
        }
    }
}

/// The starting `centerX`, `centerY`, `radiusX`, `radiusY` of a new `command` effect on layer `id`
/// of `doc` (its settings window opens with them): centred on the layer. `None` for other effects.
pub fn defaults(doc: &Document, id: LayerId, command: &str) -> Option<serde_json::Map<String, Value>> {
    if !is_placed(command) {
        return None;
    }
    let l = doc.layer(id)?;
    let mut f = SmartFilter { command: command.into(), params: json!({}), blend: photocraft_doc::BlendMode::Normal, opacity: 1.0, visible: true };
    settle(&mut f, crate::artboard_cmds::hr_canvas::layer_rect(doc, id), content(doc, l));
    let mut o = f.params.as_object().cloned()?;
    o.remove(MARK);
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(cmd: &str, p: Value) -> SmartFilter {
        SmartFilter { command: cmd.into(), params: p, blend: photocraft_doc::BlendMode::Normal, opacity: 1.0, visible: true }
    }

    #[test]
    fn a_new_twirl_is_placed_on_its_layer_and_works_inside_it() {
        let board = Rect::new(0, 0, 1000, 800);
        let layer = Rect::new(600, 100, 800, 300);
        let mut f = stage("filter.distort.twirl", json!({"angle": 50}));
        assert!(settle(&mut f, board, layer));
        assert!(!settle(&mut f, board, layer), "placed once");
        let r = bounds_for(&f, board);
        assert!(r.x0 >= 590 && r.x1 <= 810 && r.y0 >= 90 && r.y1 <= 310, "{r:?} is the layer, not the canvas");
    }

    #[test]
    fn an_old_radial_blur_keeps_a_centre_that_was_moved() {
        let board = Rect::new(0, 0, 1000, 800);
        let mut f = stage("filter.blur.radialBlur", json!({"amount": 10, "centerX": 0.2, "centerY": 0.7}));
        settle(&mut f, board, Rect::new(600, 100, 800, 300));
        assert_eq!(f.params["centerX"], json!(0.2));
        assert_eq!(bounds_for(&f, board), board, "Radial Blur blurs the whole layer");
    }
}
