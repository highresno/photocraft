//! fork(vector-panels): pixel tools on vector shapes without rasterizing them (UPSTREAM.md › Pixel tools on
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

/// The shapes a `vector.gradientFill` lays its gradient over: `"layers"` (several shapes, one
/// shared gradient), else `"layer"` or the active layer, which must be a shape itself: a Vector
/// layer alone is refused (Magnus, 2026-12-08: select the shapes that should get the gradient).
fn gradient_targets(s: &Session, p: &Value) -> Result<Vec<LayerId>> {
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    let ids = match ids_param(p) {
        Some(ids) => ids,
        None => vec![layer_param(s, p)?],
    };
    if ids.is_empty() || ids.len() > MAX_SHAPES {
        return Err(bad(GRADIENT, format!("`layers` holds 1 to {MAX_SHAPES} shapes")));
    }
    for id in &ids {
        let l = doc.layer(*id).ok_or(EngineError::NoLayer(*id))?;
        if !matches!(l.content, LayerContent::Shape(_)) {
            return Err(bad(GRADIENT, "Select the shapes to fill with a gradient"));
        }
        check_unlocked(doc, GRADIENT, *id)?;
    }
    Ok(ids)
}

/// Most shapes one shared gradient or shared edit takes.
const MAX_SHAPES: usize = 4096;

/// `"layers": [id, …]` when the param is there.
pub fn ids_param(p: &Value) -> Option<Vec<LayerId>> {
    let a = p.get("layers")?.as_array()?;
    Some(a.iter().filter_map(Value::as_u64).map(LayerId).collect())
}

/// The fills `vector.gradientFill` gives `ids` for `p` (the canvas previews a drag with them): the
/// Gradient tool's gradient with the drag's start and end in document pixels, laid out in each
/// shape's own frame. The handles are the same for every shape, so together they show one
/// continuous gradient, and each shape's part moves with it (Illustrator).
pub fn gradient_fills(s: &Session, doc: &Document, p: &Value, ids: &[LayerId]) -> Result<Vec<(LayerId, Fill)>> {
    let from = point(GRADIENT, p, "from")?;
    let to = point(GRADIENT, p, "to")?;
    // The Gradient tool's own fill (current gradient, style, reverse, dither).
    let template = crate::gradient_fill_cmds::new_layer(s, doc, p)?;
    let LayerContent::Fill(Fill::Gradient { stops, style, reverse, opacity_stops, midpoints, dither, .. }) = template.content else {
        return Err(bad(GRADIENT, "no gradient"));
    };
    let f = |v: [f64; 2]| [v[0] as f32, v[1] as f32];
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(LayerContent::Shape(sh)) = doc.layer(*id).map(|l| &l.content) else { return Err(bad(GRADIENT, "not a vector shape")) };
        let Some(frame) = shape_frame(&sh.path) else { continue };
        let (angle, scale, offset) = gf::from_handles(style, f(from), f(to), frame, 0.0);
        let fill = Fill::Gradient {
            stops: stops.clone(),
            angle,
            scale: crate::gradient_fill_cmds::clamp_scale(scale),
            style,
            reverse,
            opacity_stops: opacity_stops.clone(),
            midpoints: midpoints.clone(),
            offset,
            dither,
            align: true,
        };
        out.push((*id, fill.in_mode(doc.mode)));
    }
    if out.is_empty() {
        return Err(bad(GRADIENT, "the shapes are empty"));
    }
    Ok(out)
}

/// Puts `fills` into their shapes (or fill layers) in one History step.
pub fn put_gradients(s: &mut Session, label: &str, fills: Vec<(LayerId, Fill)>) -> Result<()> {
    s.edit(label, |doc, _| {
        let snapshot = doc.clone();
        for (id, f) in fills {
            let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
            put_gradient(&snapshot, l, f);
        }
        Ok(())
    })
}

fn gradient_fill(s: &mut Session, p: &Value) -> Result<Value> {
    let ids = gradient_targets(s, p)?;
    let fills = {
        let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
        gradient_fills(s, doc, p, &ids)?
    };
    put_gradients(s, "Gradient Fill Shape", fills)?;
    Ok(json!({"layer": ids.first().map(|l| l.0), "layers": ids.iter().map(|l| l.0).collect::<Vec<_>>()}))
}

/// Do two gradients look the same apart from where they are laid out?
fn same_look(a: &Fill, b: &Fill) -> bool {
    match (a, b) {
        (
            Fill::Gradient { stops: s1, style: y1, reverse: r1, opacity_stops: o1, midpoints: m1, dither: d1, .. },
            Fill::Gradient { stops: s2, style: y2, reverse: r2, opacity_stops: o2, midpoints: m2, dither: d2, .. },
        ) => s1 == s2 && y1 == y2 && r1 == r2 && o1 == o2 && m1 == m2 && d1 == d2,
        _ => false,
    }
}

/// The shapes among `selected` (shape layers only), when every one of them has a gradient fill
/// and they share one gradient: the same stops and the same start and end on the canvas. `None`
/// when there is no shape or they differ (the canvas then shows no handles; a new drag gives
/// them one gradient).
pub fn shared_gradient(doc: &Document, selected: &[LayerId]) -> Option<Vec<LayerId>> {
    let canvas = doc.bounds();
    let mut ids = Vec::new();
    let mut first: Option<(&Fill, [f32; 2], [f32; 2])> = None;
    for id in selected {
        let l = doc.layer(*id)?;
        if !matches!(l.content, LayerContent::Shape(_)) || crate::cmd::hr_vector_fx::is_generated(l) {
            continue;
        }
        let f = layer_gradient(l)?;
        let (a, b) = gf::fill_handles(f, gradient_frame(l, canvas))?;
        match first {
            None => first = Some((f, a, b)),
            Some((g, ga, gb)) => {
                let near = |p: [f32; 2], q: [f32; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) <= 1.0;
                if !same_look(g, f) || !near(a, ga) || !near(b, gb) {
                    return None;
                }
            }
        }
        ids.push(*id);
    }
    (!ids.is_empty() && ids.len() <= MAX_SHAPES).then_some(ids)
}

/// The shapes an edit of shape `id`'s gradient goes to: every selected shape sharing its
/// gradient, when `id` is one of them and there are several (else just `id`'s own edit).
pub fn edit_group(s: &Session, id: LayerId) -> Option<Vec<LayerId>> {
    let st = s.active()?;
    let selected = st.selected_layers();
    if !selected.contains(&id) {
        return None;
    }
    shared_gradient(&st.doc, &selected).filter(|ids| ids.len() > 1 && ids.contains(&id))
}

/// fork(vector-panels): `gradient.fill.set` / `.stop` with `"layers"`: the same edit on every listed gradient (a
/// shared gradient over several shapes), each laid out in its own frame, in one History step.
/// `edit` maps (layer, its gradient, canvas) to the new gradient.
pub fn edit_many(s: &mut Session, cmd: &str, ids: &[LayerId], edit: impl Fn(&Layer, &Fill, Rect) -> Result<Fill>) -> Result<()> {
    if ids.len() > MAX_SHAPES {
        return Err(bad(cmd, "too many layers"));
    }
    let mut fills = Vec::with_capacity(ids.len());
    {
        let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
        let canvas = doc.bounds();
        for id in ids {
            let l = doc.layer(*id).ok_or(EngineError::NoLayer(*id))?;
            let f = layer_gradient(l).ok_or_else(|| bad(cmd, format!("layer \"{}\" has no gradient", l.name)))?;
            check_unlocked(doc, cmd, *id)?;
            let new = edit(l, f, canvas)?;
            if new != *f {
                fills.push((*id, new.in_mode(doc.mode)));
            }
        }
    }
    if fills.is_empty() {
        return Ok(());
    }
    put_gradients(s, "Edit Gradient Fill", fills)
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
            params: r#"{"from":[x,y],"to":[x,y],"layer":id?,"layers":[id,…]?,"style":"linear|radial|angle|reflected|diamond"?,"reverse":bool?,"dither":bool?,"gradient":preset?} (the shape, or every listed shape, gets the current gradient as fill: one gradient from `from` to `to` shared by all, each part laid out in its shape's bounds; a Vector layer alone is refused) → {layer, layers}"#,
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
    fn several_shapes_share_one_gradient() {
        let (mut s, a) = rect();
        let b = LayerId(s.execute("shape.create", json!({"rect": [60, 10, 90, 50], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap());
        s.execute("vector.gradientFill", json!({"layers": [a.0, b.0], "from": [10, 30], "to": [90, 30]})).unwrap();
        let get = |s: &mut Session, id: LayerId| s.execute("gradient.fill.get", json!({"layer": id.0})).unwrap();
        let (ga, gb) = (get(&mut s, a), get(&mut s, b));
        assert_eq!(ga["from"], gb["from"], "one gradient: the same start for both shapes");
        s.execute("gradient.fill.set", json!({"layer": a.0, "layers": [a.0, b.0], "to": [90, 60]})).unwrap();
        let (ga, gb) = (get(&mut s, a), get(&mut s, b));
        assert_eq!(ga["to"], gb["to"], "a shared edit keeps them together");
    }

    #[test]
    fn only_shapes_get_a_gradient() {
        let (mut s, a) = rect();
        s.execute("layer.new.layer", json!({})).unwrap();
        let pixel = s.active().unwrap().active_layer.unwrap().0;
        assert!(s.execute("vector.gradientFill", json!({"from": [10, 30], "to": [60, 30]})).is_err());
        assert!(s.execute("vector.gradientFill", json!({"layers": [a.0, pixel], "from": [10, 30], "to": [60, 30]})).is_err());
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
