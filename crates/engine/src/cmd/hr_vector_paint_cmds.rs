//! fork: pixel tools on vector shapes without rasterizing them (UPSTREAM.md › Pixel tools on
//! vectors).
//!
//! - `vector.paintInside` puts a new pixel layer right above a vector shape or Vector layer,
//!   clipped to it, so brush strokes stay inside the shape and the shape stays editable. With
//!   `"mode":"dodgeBurn"` the layer is 50 % grey in Overlay, the usual non-destructive layer for
//!   Dodge and Burn.
//! - `vector.fillAt` gives the shape under a point (the active shape, or the topmost shape of the
//!   active Vector layer there) the foreground colour as its fill: the Paint Bucket on a shape.
//! - `vector.gradientFill` gives that shape a gradient fill laid out by a drag, from the current
//!   gradient: the Gradient tool on a shape.
//!
//! Each is one History step, and the result is ordinary PSD layers and shape fills.
//!
//! A shape's gradient fill then stays editable like a Gradient Fill layer's: `gradient.fill.set`,
//! `.stop` and `.get` take a vector shape too (the helpers below), so the Gradient tool's canvas
//! widget and the Properties panel's stops editor work on it unchanged.

use photocraft_color::{BlendMode, Color, ColorMode};
use photocraft_compose::gradient_fill as gf;
use photocraft_doc::{Document, Fill, Layer, LayerContent, LayerId, Path};
use photocraft_geom::Rect;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, layer_param};
use crate::hr_vector_layer::is_vector_layer;
use crate::vector_cmds::{bad, refresh_shape};
use crate::{EngineError, Result, Session};

const PAINT: &str = "vector.paintInside";
const FILL_AT: &str = "vector.fillAt";
const GRADIENT: &str = "vector.gradientFill";

/// How deep a Vector layer's groups are searched for the shape under a point.
const MAX_DEPTH: usize = 32;

/// Is `l` a vector shape or a Vector layer?
fn is_vector(l: &Layer) -> bool {
    crate::hr_vector_layer::is_vector_kind(l)
}

fn point(cmd: &str, p: &Value, k: &str) -> Result<[f64; 2]> {
    let a = p.get(k).and_then(Value::as_array).filter(|a| a.len() == 2).ok_or_else(|| bad(cmd, format!("`{k}` is [x, y]")))?;
    let c = |i: usize| a.get(i).and_then(Value::as_f64).filter(|v| v.is_finite() && v.abs() <= 1.0e6);
    match (c(0), c(1)) {
        (Some(x), Some(y)) => Ok([x, y]),
        _ => Err(bad(cmd, format!("`{k}` is [x, y] with finite numbers"))),
    }
}

/// Does the filled area of `path` cover document point `at`?
fn covers(path: &Path, at: [f64; 2]) -> bool {
    let (x, y) = (at[0].floor() as i32, at[1].floor() as i32);
    photocraft_vector::path_coverage(path, Rect::new(x, y, x.saturating_add(1), y.saturating_add(1))).first().is_some_and(|v| *v >= 0.5)
}

/// The topmost visible shape among `layers` (bottom first) whose fill covers `at`.
fn shape_under(layers: &[Layer], at: [f64; 2], depth: usize) -> Option<LayerId> {
    if depth > MAX_DEPTH {
        return None;
    }
    layers.iter().rev().filter(|l| l.visible).find_map(|l| match &l.content {
        LayerContent::Shape(sh) if covers(&sh.path, at) => Some(l.id),
        LayerContent::Group(g) => shape_under(&g.children, at, depth + 1),
        _ => None,
    })
}

/// The shape `p` names (`"layer"`), else the active shape, else the topmost shape of the active
/// Vector layer under `at`.
fn target_shape(s: &Session, cmd: &str, p: &Value, at: [f64; 2]) -> Result<LayerId> {
    let id = layer_param(s, p)?;
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    let l = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    match &l.content {
        LayerContent::Shape(_) => Ok(id),
        LayerContent::Group(g) if is_vector_layer(l) => shape_under(&g.children, at, 0).ok_or_else(|| bad(cmd, "no vector shape under the point")),
        _ => Err(bad(cmd, "the layer is not a vector shape or a Vector layer")),
    }
}

fn check_unlocked(doc: &Document, cmd: &str, id: LayerId) -> Result<()> {
    let locks = doc.effective_locks(id);
    if locks.all || locks.pixels {
        return Err(bad(cmd, "the layer is locked"));
    }
    Ok(())
}

fn paint_inside(s: &mut Session, p: &Value) -> Result<Value> {
    let id = layer_param(s, p)?;
    let dodge_burn = match p.get("mode").and_then(Value::as_str).unwrap_or("paint") {
        "paint" => false,
        "dodgeBurn" => true,
        other => return Err(bad(PAINT, format!("unknown `mode` \"{other}\" (paint or dodgeBurn)"))),
    };
    {
        let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
        let l = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
        if !is_vector(l) {
            return Err(bad(PAINT, "the layer is not a vector shape or a Vector layer"));
        }
        if dodge_burn && !matches!(doc.mode, ColorMode::Rgb | ColorMode::Grayscale) {
            return Err(bad(PAINT, "Dodge and Burn layers need an RGB or Grayscale document"));
        }
    }
    let label = if dodge_burn { "Dodge and Burn Layer" } else { "Paint Inside" };
    let new_id = s.edit(label, |doc, active| {
        let fmt = doc.pixel_format();
        let mut layer = Layer::raster(doc.next_layer_name(if dodge_burn { "Dodge and Burn" } else { "Paint" }), fmt);
        if dodge_burn {
            let mut px = vec![0.5f32; fmt.channels()];
            if fmt.alpha
                && let Some(a) = px.last_mut()
            {
                *a = 1.0;
            }
            let bounds = doc.bounds();
            if let LayerContent::Raster(surface) = &mut layer.content {
                surface.fill_rect(bounds, &px);
            }
            layer.blend = BlendMode::Overlay;
        }
        layer.clipped = true;
        let new_id = doc.insert_above(Some(id), layer);
        *active = Some(new_id);
        Ok(new_id)
    })?;
    crate::layer_multi_cmds::reselect(s, vec![new_id], Some(new_id));
    Ok(json!({"layer": new_id.0}))
}

fn set_fill(s: &mut Session, cmd: &str, label: &str, id: LayerId, fill: Fill) -> Result<Value> {
    check_unlocked(&s.active().ok_or(EngineError::NoDocument)?.doc, cmd, id)?;
    s.edit(label, |doc, _| {
        let snapshot = doc.clone();
        let mode = doc.mode;
        let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
        let LayerContent::Shape(sh) = &mut l.content else { return Err(bad(cmd, "not a vector shape")) };
        sh.fill = Some(fill.in_mode(mode));
        sh.psd_raw = None;
        refresh_shape(&snapshot, sh);
        Ok(())
    })?;
    Ok(json!({"layer": id.0}))
}

fn fill_at(s: &mut Session, p: &Value) -> Result<Value> {
    let at = point(FILL_AT, p, "at")?;
    let id = target_shape(s, FILL_AT, p, at)?;
    let fg = s.tools.foreground;
    set_fill(s, FILL_AT, "Fill Shape", id, Fill::Solid(Color::rgba(fg[0], fg[1], fg[2], fg[3])))
}

fn gradient_fill(s: &mut Session, p: &Value) -> Result<Value> {
    let from = point(GRADIENT, p, "from")?;
    let to = point(GRADIENT, p, "to")?;
    let id = target_shape(s, GRADIENT, p, from)?;
    let (fill, frame) = {
        let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
        let Some(LayerContent::Shape(sh)) = doc.layer(id).map(|l| &l.content) else { return Err(bad(GRADIENT, "not a vector shape")) };
        let frame = shape_frame(&sh.path).ok_or_else(|| bad(GRADIENT, "the shape is empty"))?;
        // The Gradient tool's own fill (current gradient, style, reverse, dither), laid out below
        // in the shape's bounds instead of the canvas.
        let template = crate::gradient_fill_cmds::new_layer(s, doc, p)?;
        let LayerContent::Fill(fill) = template.content else { return Err(bad(GRADIENT, "no gradient")) };
        (fill, frame)
    };
    let Fill::Gradient { stops, style, reverse, opacity_stops, midpoints, dither, .. } = fill else {
        return Err(bad(GRADIENT, "no gradient"));
    };
    let f = |v: [f64; 2]| [v[0] as f32, v[1] as f32];
    let (angle, scale, offset) = gf::from_handles(style, f(from), f(to), frame, 0.0);
    let fill = Fill::Gradient {
        stops,
        angle,
        scale: crate::gradient_fill_cmds::clamp_scale(scale),
        style,
        reverse,
        opacity_stops,
        midpoints,
        offset,
        dither,
        align: true,
    };
    set_fill(s, GRADIENT, "Gradient Fill Shape", id, fill)
}

/// The frame a vector shape's aligned gradient is laid out in: its path's bounds, rounded out
/// (what `vector.gradientFill` lays the drag out in).
pub fn shape_frame(path: &Path) -> Option<Rect> {
    let (x0, y0, x1, y1) = path.control_bounds()?;
    let frame = Rect::new(x0.floor() as i32, y0.floor() as i32, x1.ceil() as i32, y1.ceil() as i32);
    (!frame.is_empty()).then_some(frame)
}

/// The editable gradient of `l`: a Gradient Fill layer's fill or a vector shape's gradient fill.
pub fn layer_gradient(l: &Layer) -> Option<&Fill> {
    match &l.content {
        LayerContent::Fill(f @ Fill::Gradient { .. }) => Some(f),
        LayerContent::Shape(sh) => sh.fill.as_ref().filter(|f| matches!(f, Fill::Gradient { .. })),
        _ => None,
    }
}

/// The frame `l`'s gradient is laid out in: a shape's path bounds ("Align with layer" on) or the
/// canvas, else the fill layer's frame (`photocraft_compose::fill_frame`).
pub fn gradient_frame(l: &Layer, canvas: Rect) -> Rect {
    match &l.content {
        LayerContent::Shape(sh) => match &sh.fill {
            Some(Fill::Gradient { align: false, .. }) => canvas,
            _ => shape_frame(&sh.path).unwrap_or(canvas),
        },
        _ => photocraft_compose::fill_frame(l, canvas),
    }
}

/// Puts gradient `f` (already in the document's mode) into `l`: a fill layer's content, or a
/// shape's fill (re-rendered). Used by the commands and by the canvas's live preview alike.
pub fn put_gradient(doc: &Document, l: &mut Layer, f: Fill) {
    match &mut l.content {
        LayerContent::Shape(sh) => {
            sh.fill = Some(f);
            sh.psd_raw = None;
            refresh_shape(doc, sh);
        }
        c => *c = LayerContent::Fill(f),
    }
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: PAINT,
            label: "Paint Inside",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":id?,"mode":"paint"|"dodgeBurn"="paint"} (a vector shape or Vector layer; a new pixel layer clipped to it, above it, becomes active; dodgeBurn: 50 % grey in Overlay) → {layer}"#,
            enabled: has_doc,
            run: paint_inside,
            journal: true,
        },
        CommandSpec {
            id: FILL_AT,
            label: "Fill Shape",
            menu: &[],
            shortcut: None,
            params: r#"{"at":[x,y],"layer":id?} (the layer's shape, or the topmost shape of a Vector layer under the point, gets the foreground colour as fill) → {layer}"#,
            enabled: has_doc,
            run: fill_at,
            journal: true,
        },
        CommandSpec {
            id: GRADIENT,
            label: "Gradient Fill Shape",
            menu: &[],
            shortcut: None,
            params: r#"{"from":[x,y],"to":[x,y],"layer":id?,"style":"linear|radial|angle|reflected|diamond"?,"reverse":bool?,"dither":bool?,"gradient":preset?} (the layer's shape, or the topmost shape of a Vector layer under `from`, gets the current gradient as fill, laid out by the drag in the shape's bounds) → {layer}"#,
            enabled: has_doc,
            run: gradient_fill,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use photocraft_doc::{Fill, LayerContent, LayerId};
    use serde_json::json;

    use crate::Session;

    fn rect() -> (Session, LayerId) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 100, "height": 100, "background": "white"})).unwrap();
        let id = s.execute("shape.create", json!({"rect": [10, 10, 50, 50], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap();
        (s, LayerId(id))
    }

    #[test]
    fn paint_inside_adds_a_clipped_pixel_layer_above_the_shape() {
        let (mut s, shape) = rect();
        let r = s.execute("vector.paintInside", json!({})).unwrap();
        let doc = &s.active().unwrap().doc;
        let new = doc.layer(LayerId(r["layer"].as_u64().unwrap())).unwrap();
        assert!(new.clipped && matches!(new.content, LayerContent::Raster(_)));
        assert!(matches!(doc.layer(shape).unwrap().content, LayerContent::Shape(_)), "the shape stays a shape");
    }

    #[test]
    fn fill_at_and_gradient_change_the_shape_fill() {
        let (mut s, shape) = rect();
        s.execute("vector.gradientFill", json!({"from": [10, 30], "to": [60, 30]})).unwrap();
        let fill = |s: &Session| match &s.active().unwrap().doc.layer(shape).unwrap().content {
            LayerContent::Shape(sh) => sh.fill.clone(),
            _ => None,
        };
        assert!(matches!(fill(&s), Some(Fill::Gradient { align: true, .. })));
        s.execute("vector.fillAt", json!({"at": [30, 30]})).unwrap();
        assert!(matches!(fill(&s), Some(Fill::Solid(_))));
    }

    #[test]
    fn a_shape_gradient_is_edited_like_a_gradient_fill_layer() {
        let (mut s, shape) = rect();
        s.execute("vector.gradientFill", json!({"from": [10, 30], "to": [50, 30]})).unwrap();
        let before = s.execute("gradient.fill.get", json!({"layer": shape.0})).unwrap();
        s.execute("gradient.fill.set", json!({"layer": shape.0, "to": [30, 50]})).unwrap();
        s.execute("gradient.fill.stop", json!({"layer": shape.0, "action": "add", "location": 0.5})).unwrap();
        let after = s.execute("gradient.fill.get", json!({"layer": shape.0})).unwrap();
        assert_ne!(before["angle"], after["angle"], "the end handle moved");
        assert!(after["stops"].as_array().unwrap().len() > before["stops"].as_array().unwrap().len());
        assert!(matches!(s.active().unwrap().doc.layer(shape).unwrap().content, LayerContent::Shape(_)), "still a shape");
    }

    #[test]
    fn bad_params_are_errors() {
        let (mut s, _) = rect();
        assert!(s.execute("vector.fillAt", json!({})).is_err());
        assert!(s.execute("vector.gradientFill", json!({"from": [1, 1]})).is_err());
        assert!(s.execute("vector.paintInside", json!({"mode": "x"})).is_err());
        s.execute("layer.new.layer", json!({})).unwrap();
        assert!(s.execute("vector.paintInside", json!({})).is_err(), "a pixel layer is not a vector");
    }
}
