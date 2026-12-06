//! fork: Image Trace, Simplify and Smooth (UPSTREAM.md › Image Trace, Simplify and Smooth).
//!
//! - `image.trace` traces the active layer's pixels (a pixel layer, Smart Object, shape or type
//!   layer, as it looks) with Vector's tracer (`vectorcraft-trace`, copied in `crates/hr-trace`) and
//!   puts the result in a new Vector layer above it: by default one vector shape per colour, or one
//!   per traced shape. With a selection only the selected part is traced. The source layer is
//!   hidden. One History step.
//! - `vector.simplify` and `vector.smooth` refit the selected vector shapes (a selected Vector layer
//!   stands for the shapes in it) with Vector's Object › Path › Simplify and Smooth
//!   (`vectorcraft-pathops`, copied in `crates/hr-pathops`).
//!
//! The dialogs are the generated command dialogs with live canvas preview (`filter_dialog`, fork
//! lines there); `preset_fields` fills the trace dialog when its preset changes.

use photocraft_color::Color;
use photocraft_doc::{Fill, Layer, LayerContent, LayerId, LineCap, LineJoin, Path, ShapeLayer, ShapeStroke, StrokeAlign, Subpath};
use serde_json::{Map, Value, json};
use vectorcraft_geom::{Anchor, AnchorKind, PathData, Point, SubPath};
use vectorcraft_pathops as po;
use vectorcraft_trace::{Method, Mode, Palette, Raster, TraceParams};

use super::hr_pathfinder_cmds::{shape_of, targets_for, to_photo};
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, has_doc, refresh_shape};
use crate::{EngineError, Result, Session};

const TRACE: &str = "image.trace";
const SIMPLIFY: &str = "vector.simplify";
const SMOOTH: &str = "vector.smooth";

/// The preset that leaves the fields as they are.
pub const CUSTOM: &str = "Custom";

/// More anchor points than one trace makes (a photo at high fidelity can make millions).
const MAX_ANCHORS: usize = 3_000_000;

/// With Separate Shapes, more shapes than this are joined by colour instead (the Layers panel and
/// the renderer slow down with tens of thousands of layers).
const MAX_SEPARATE: usize = 3_000;

const MODES: &[(&str, Mode)] = &[("Black and White", Mode::BlackAndWhite), ("Grayscale", Mode::Grayscale), ("Color", Mode::Color), ("Flat Logo", Mode::Logo)];
const PALETTES: &[(&str, Palette)] = &[("Limited", Palette::Limited), ("Full Tone", Palette::FullTone), ("Automatic", Palette::Automatic)];
const METHODS: &[(&str, Method)] = &[("Abutting", Method::Abutting), ("Overlapping", Method::Overlapping)];

fn name_of<T: PartialEq + Copy>(table: &[(&'static str, T)], v: T) -> &'static str {
    table.iter().find(|(_, t)| *t == v).map_or("", |(n, _)| n)
}

fn pick<T: Copy>(cmd: &str, table: &[(&'static str, T)], p: &Value, key: &str) -> Result<Option<T>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            table.iter().find(|(n, _)| n.eq_ignore_ascii_case(s.trim())).map(|(_, t)| Some(*t)).ok_or_else(|| bad(cmd, format!("unknown `{key}` \"{s}\"")))
        }
        Some(_) => Err(bad(cmd, format!("`{key}` must be a string"))),
    }
}

fn num(cmd: &str, p: &Value, key: &str, lo: f64, hi: f64) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|n| n.is_finite()).map(|n| Some(n.clamp(lo, hi))).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
    }
}

fn flag(cmd: &str, p: &Value, key: &str) -> Result<Option<bool>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be true or false"))),
    }
}

/// The dialog's fields for preset `name` (`None` for an unknown name or [`CUSTOM`]).
pub fn preset_fields(name: &str) -> Option<Map<String, Value>> {
    let t = vectorcraft_trace::preset(name)?;
    let mut m = Map::new();
    m.insert("mode".into(), json!(name_of(MODES, t.mode)));
    m.insert("palette".into(), json!(name_of(PALETTES, t.palette)));
    m.insert("threshold".into(), json!(t.threshold));
    m.insert("colors".into(), json!(t.colors));
    m.insert("paths".into(), json!(t.paths));
    m.insert("corners".into(), json!(t.corners));
    m.insert("noise".into(), json!(t.noise));
    m.insert("method".into(), json!(name_of(METHODS, t.method)));
    m.insert("fills".into(), json!(t.fills));
    m.insert("strokes".into(), json!(t.strokes));
    m.insert("strokeWidth".into(), json!(t.stroke_width));
    m.insert("ignoreWhite".into(), json!(t.ignore_white));
    m.insert("snapCurvesToLines".into(), json!(t.snap_curves_to_lines));
    m.insert("shapes".into(), json!(t.shapes));
    Some(m)
}

/// The tracer's parameters: the preset's, with every field given on top.
fn trace_params(p: &Value) -> Result<TraceParams> {
    let c = TRACE;
    let preset = match p.get("preset") {
        None | Some(Value::Null) => "Default".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err(bad(c, "`preset` must be a string")),
    };
    let mut t = if preset.eq_ignore_ascii_case(CUSTOM) {
        TraceParams::default()
    } else {
        vectorcraft_trace::preset(&preset).ok_or_else(|| bad(c, format!("unknown `preset` \"{preset}\"")))?
    };
    if let Some(v) = pick(c, MODES, p, "mode")? {
        t.mode = v;
    }
    if let Some(v) = pick(c, PALETTES, p, "palette")? {
        t.palette = v;
    }
    if let Some(v) = pick(c, METHODS, p, "method")? {
        t.method = v;
    }
    if let Some(v) = num(c, p, "threshold", 0.0, 255.0)? {
        t.threshold = v.round() as u8;
    }
    if let Some(v) = num(c, p, "colors", 1.0, 256.0)? {
        t.colors = v.round() as u32;
    }
    if let Some(v) = num(c, p, "paths", 0.0, 100.0)? {
        t.paths = v;
    }
    if let Some(v) = num(c, p, "corners", 0.0, 100.0)? {
        t.corners = v;
    }
    if let Some(v) = num(c, p, "noise", 1.0, 1000.0)? {
        t.noise = v.round() as u32;
    }
    if let Some(v) = num(c, p, "strokeWidth", 0.1, 1000.0)? {
        t.stroke_width = v;
    }
    if let Some(v) = flag(c, p, "fills")? {
        t.fills = v;
    }
    if let Some(v) = flag(c, p, "strokes")? {
        t.strokes = v;
    }
    if let Some(v) = flag(c, p, "ignoreWhite")? {
        t.ignore_white = v;
    }
    if let Some(v) = flag(c, p, "snapCurvesToLines")? {
        t.snap_curves_to_lines = v;
    }
    if let Some(v) = flag(c, p, "shapes")? {
        t.shapes = v;
    }
    if !t.fills && !t.strokes {
        t.fills = true;
    }
    // Groups come from the Vector layer; gradients are not mapped to Photo's fills yet.
    t.auto_grouping = false;
    t.gradients = false;
    Ok(t)
}

fn sub_from(sp: &SubPath, op: photocraft_doc::PathOp, dx: f64, dy: f64) -> Subpath {
    let p = |q: Point| photocraft_geom::Point { x: q.x + dx, y: q.y + dy };
    let knots = sp
        .anchors
        .iter()
        .map(|a| photocraft_doc::Knot { anchor: p(a.p), in_ctrl: p(a.h_in), out_ctrl: p(a.h_out), smooth: a.kind == AnchorKind::Smooth })
        .collect();
    Subpath { closed: sp.closed, knots, op }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn color(c: [u8; 3]) -> Color {
    Color::rgb(f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0)
}

/// One traced look: a fill colour, or a stroke of a colour, width and cap.
#[derive(PartialEq)]
struct Look {
    color: [u8; 3],
    stroke: Option<(u64, bool)>,
}

fn shape_for(look: &Look, path: Path) -> ShapeLayer {
    let paint = Fill::Solid(color(look.color));
    match look.stroke {
        None => ShapeLayer { path, fill: Some(paint), ..ShapeLayer::default() },
        Some((w, square)) => ShapeLayer {
            path,
            fill: None,
            stroke: Some(ShapeStroke {
                width: (f64::from_bits(w) as f32).max(0.1),
                paint,
                align: StrokeAlign::Center,
                cap: if square { LineCap::Square } else { LineCap::Round },
                join: LineJoin::Round,
                ..ShapeStroke::default()
            }),
            ..ShapeLayer::default()
        },
    }
}

fn image_trace(s: &mut Session, p: &Value) -> Result<Value> {
    let params = trace_params(p)?;
    let separate = flag(TRACE, p, "separateShapes")?.unwrap_or(false);
    let hide = flag(TRACE, p, "hideSource")?.unwrap_or(true);
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let source = d.active_layer.ok_or_else(|| bad(TRACE, "select the layer to trace"))?;
    let layer = d.doc.layer(source).ok_or(EngineError::NoLayer(source))?;
    let surf =
        layer.source_surface().ok_or_else(|| bad(TRACE, "Image Trace needs a layer with pixels: select a pixel layer, Smart Object, shape or type layer"))?;
    let area = surf.content_bounds().intersect(&d.doc.bounds());
    if area.is_empty() {
        return Err(bad(TRACE, "the layer is empty"));
    }
    let (w, h) = (area.width(), area.height());
    let mut px = photocraft_algo::selection::rgba8_image(surf, area);
    // With a selection, only what it selects (its partial pixels partly).
    if let Some(sel) = d.doc.selection.as_ref() {
        let mask = photocraft_algo::selection::mask_from_surface(Some(sel), area);
        for (q, m) in px.iter_mut().zip(mask) {
            q[3] = (f32::from(q[3]) * m.clamp(0.0, 1.0)).round() as u8;
        }
    }
    let raster = Raster { width: w, height: h, rgba: px.into_iter().flatten().collect() };
    let result = vectorcraft_trace::trace_within(&raster, &params, MAX_ANCHORS).map_err(|e| bad(TRACE, e.to_string()))?;
    if result.paths.is_empty() {
        return Err(bad(TRACE, "nothing to trace with these settings"));
    }
    let (dx, dy) = (f64::from(area.x0), f64::from(area.y0));
    let photo = |pd: &PathData| -> Path {
        let mut path = to_photo(pd);
        for sp in &mut path.subpaths {
            for k in &mut sp.knots {
                for q in [&mut k.anchor, &mut k.in_ctrl, &mut k.out_ctrl] {
                    q.x += dx;
                    q.y += dy;
                }
            }
        }
        path
    };
    let look = |t: &vectorcraft_trace::TracedPath| Look { color: t.color, stroke: t.stroke.map(|w| (w.to_bits(), t.square_caps)) };
    // Bottom-most first, as the tracer gives them.
    let mut made: Vec<(String, ShapeLayer)> = Vec::new();
    let joined = !separate || result.paths.len() > MAX_SEPARATE;
    if joined {
        // One shape per look, in the order each look first appears; a look's paths never overlap
        // each other (each colour's own areas), so they make one even-odd path.
        let mut groups: Vec<(Look, Vec<Subpath>)> = Vec::new();
        for t in &result.paths {
            let l = look(t);
            let i = match groups.iter().position(|(g, _)| *g == l) {
                Some(i) => i,
                None => {
                    groups.push((l, Vec::new()));
                    groups.len() - 1
                }
            };
            let subs = t.path.subpaths.iter().filter(|sp| sp.anchors.len() >= 2).map(|sp| sub_from(sp, photocraft_doc::PathOp::Join, dx, dy));
            if let Some((_, v)) = groups.get_mut(i) {
                v.extend(subs);
            }
        }
        for (l, mut subs) in groups {
            if let Some(first) = subs.first_mut() {
                first.op = photocraft_doc::PathOp::Combine;
            } else {
                continue;
            }
            let path = Path { subpaths: subs, fill_rule: photocraft_doc::FillRule::EvenOdd, inverted: false };
            made.push((hex(l.color), shape_for(&l, path)));
        }
    } else {
        for t in &result.paths {
            let path = photo(&t.path);
            if path.subpaths.is_empty() {
                continue;
            }
            made.push((hex(t.color), shape_for(&look(t), path)));
        }
    }
    for (_, sh) in &made {
        photocraft_vector::flatten::validate_shape(&sh.path, sh.stroke.as_ref()).map_err(|e| bad(TRACE, e))?;
    }
    let anchors = result.anchor_count();
    let colors = result.palette.len();
    let count = made.len();
    let vector = s.edit("Image Trace", |doc, active| {
        let snapshot = doc.clone();
        let name = doc.next_layer_name("Image Trace");
        let mut group = crate::hr_vector_layer::new_layer(name);
        if let Some(children) = group.children_mut() {
            for (n, mut sh) in made {
                refresh_shape(&snapshot, &mut sh);
                children.push(Layer::new(n, LayerContent::Shape(sh)));
            }
        }
        let id = doc.insert_above(Some(source), group);
        if hide && let Some(l) = doc.layer_mut(source) {
            l.visible = false;
        }
        *active = Some(id);
        Ok(id)
    })?;
    crate::layer_multi_cmds::reselect(s, vec![vector], Some(vector));
    Ok(json!({"layer": vector.0, "shapes": count, "anchors": anchors, "colors": colors, "joinedByColor": joined && separate}))
}

// ---------- Simplify and Smooth ----------

fn to_vector(sp: &Subpath) -> SubPath {
    let pt = |q: photocraft_geom::Point| Point::new(q.x, q.y);
    let anchors = sp
        .knots
        .iter()
        .map(|k| Anchor { p: pt(k.anchor), h_in: pt(k.in_ctrl), h_out: pt(k.out_ctrl), kind: if k.smooth { AnchorKind::Smooth } else { AnchorKind::Corner } })
        .collect();
    SubPath::new(anchors, sp.closed)
}

/// `path` with each subpath of two or more anchors refitted by `f`, keeping its operation.
fn refit(path: &Path, f: &dyn Fn(&PathData) -> PathData) -> Path {
    let mut out = path.clone();
    out.subpaths = path
        .subpaths
        .iter()
        .filter_map(|sp| {
            if sp.knots.len() < 2 {
                return Some(sp.clone());
            }
            let fitted = f(&PathData::new(vec![to_vector(sp)]));
            fitted.subpaths.first().filter(|v| v.anchors.len() >= 2).map(|v| sub_from(v, sp.op, 0.0, 0.0))
        })
        .collect();
    out
}

fn anchors_of(path: &Path) -> usize {
    path.subpaths.iter().map(|sp| sp.knots.len()).sum()
}

/// The selected shapes' bounds' longer side, in px.
fn selection_size(s: &Session, ids: &[LayerId]) -> f64 {
    let Some(d) = s.active() else { return 0.0 };
    let mut b: Option<(f64, f64, f64, f64)> = None;
    for id in ids {
        let Ok((_, sh)) = shape_of(&d.doc, *id) else { continue };
        for k in sh.path.subpaths.iter().flat_map(|sp| sp.knots.iter()) {
            let (x, y) = (k.anchor.x, k.anchor.y);
            b = Some(match b {
                None => (x, y, x, y),
                Some((a, c, e, g)) => (a.min(x), c.min(y), e.max(x), g.max(y)),
            });
        }
    }
    b.map_or(0.0, |(x0, y0, x1, y1)| (x1 - x0).max(y1 - y0))
}

/// Auto-Simplify's level for the selected vector shapes (the Simplify dialog opens at it).
pub fn auto_simplify_level(s: &Session) -> f64 {
    let ids = targets_for(s, SIMPLIFY).unwrap_or_default();
    po::auto_simplify_level(selection_size(s, &ids))
}

fn edit_shapes(s: &mut Session, cmd: &str, label: &str, f: &dyn Fn(&Path) -> Path) -> Result<Value> {
    let ids = targets_for(s, cmd)?;
    if ids.is_empty() {
        return Err(bad(cmd, "select vector shapes, or a Vector layer holding them"));
    }
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    let mut changes = Vec::with_capacity(ids.len());
    let (mut before, mut after) = (0usize, 0usize);
    for id in &ids {
        let (_, sh) = shape_of(doc, *id)?;
        let path = f(&sh.path);
        before += anchors_of(&sh.path);
        after += anchors_of(&path);
        photocraft_vector::flatten::validate_shape(&path, sh.stroke.as_ref()).map_err(|e| bad(cmd, e))?;
        changes.push((*id, path));
    }
    s.edit(label, |doc, _| {
        let snapshot = doc.clone();
        for (id, path) in changes {
            if let Some(Layer { content: LayerContent::Shape(sh), .. }) = doc.layer_mut(id) {
                sh.path = path;
                sh.live = None;
                sh.psd_raw = None;
                refresh_shape(&snapshot, sh);
            }
        }
        Ok(())
    })?;
    Ok(json!({"layers": ids.iter().map(|i| i.0).collect::<Vec<_>>(), "before": before, "after": after}))
}

fn simplify(s: &mut Session, p: &Value) -> Result<Value> {
    let auto = flag(SIMPLIFY, p, "auto")?.unwrap_or(false);
    let level = match num(SIMPLIFY, p, "level", 0.0, 100.0)? {
        Some(l) if !auto => l.round(),
        _ => auto_simplify_level(s),
    };
    let corner = num(SIMPLIFY, p, "cornerAngle", 0.0, 180.0)?.unwrap_or(30.0);
    let straight = flag(SIMPLIFY, p, "straightLines")?.unwrap_or(false);
    let opts = po::SimplifyOptions {
        tolerance: po::simplify_level_tolerance(level).clamp(1e-4, 1e4),
        corner_angle_deg: corner,
        straight_lines: straight,
        ..Default::default()
    };
    let mut out = edit_shapes(s, SIMPLIFY, "Simplify", &|path| refit(path, &|pd| po::simplify_with(pd, &opts)))?;
    out["level"] = json!(level);
    Ok(out)
}

fn smooth(s: &mut Session, p: &Value) -> Result<Value> {
    let level = num(SMOOTH, p, "level", 0.0, 100.0)?.unwrap_or(po::SMOOTH_AUTO_LEVEL).round();
    let mut out = edit_shapes(s, SMOOTH, "Smooth", &|path| refit(path, &|pd| po::smooth_level(pd, level)))?;
    out["level"] = json!(level);
    Ok(out)
}

fn has_layer(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    d.active_layer.and_then(|id| d.doc.layer(id)).and_then(Layer::surface).map(|_| ()).ok_or_else(|| "select a layer with pixels".into())
}

/// The trace dialog's preset list, in panel order, then Custom.
pub const TRACE_PARAMS: &str = concat!(
    r#"{"preset":"Default|Auto Color|High Fidelity Photo|Low Fidelity Photo|3 Colors|6 Colors|16 Colors|Shades of Gray|Black and White Logo|Sketched Art|Silhouettes|Line Art|Technical Drawing|Outline|Flat Logo|Custom"="Default","#,
    r#""mode":"Black and White|Grayscale|Color|Flat Logo"="Black and White","palette":"Limited|Full Tone|Automatic"="Limited","#,
    r#""threshold":0..255=128,"colors":1..256=6,"paths":0..100=50,"corners":0..100=75,"noise":1..100=25,"#,
    r#""method":"Abutting|Overlapping"="Abutting","fills":bool=true,"strokes":bool=false,"strokeWidth":1..100=10,"#,
    r#""ignoreWhite":bool=false,"snapCurvesToLines":bool=false,"shapes":bool=false,"separateShapes":bool=false,"hideSource":bool=true}"#
);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: TRACE, label: "Image Trace…", menu: &[], shortcut: None, params: TRACE_PARAMS, enabled: has_layer, run: image_trace, journal: true
        },
        CommandSpec {
            id: SIMPLIFY,
            label: "Simplify…",
            menu: &[],
            shortcut: None,
            params: r#"{"level":0..100=50,"cornerAngle":0..180=30,"straightLines":bool=false} (or "auto":true; the selected vector shapes, or the shapes in a selected Vector layer) → {layers,before,after,level}"#,
            enabled: has_doc,
            run: simplify,
            journal: true,
        },
        CommandSpec {
            id: SMOOTH,
            label: "Smooth…",
            menu: &[],
            shortcut: None,
            params: r#"{"level":0..100=50} (the selected vector shapes, or the shapes in a selected Vector layer) → {layers,before,after,level}"#,
            enabled: has_doc,
            run: smooth,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    /// A layer with a black and a red square over a white background.
    fn art() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 160, "height": 120, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("select.rect", json!({"x": 10, "y": 10, "width": 60, "height": 60})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#000000"})).unwrap();
        s.execute("select.rect", json!({"x": 90, "y": 20, "width": 50, "height": 50})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#FF0000"})).unwrap();
        s.execute("select.deselect", json!({})).unwrap();
        s
    }

    #[test]
    fn trace_makes_a_vector_layer_and_undo_removes_it() {
        let mut s = art();
        let before = s.active().unwrap().doc.walk().len();
        let r = s.execute("image.trace", json!({"preset": "6 Colors"})).unwrap();
        assert!(r["shapes"].as_u64().unwrap() >= 2, "{r}");
        assert!(s.active().unwrap().doc.walk().len() > before);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.active().unwrap().doc.walk().len(), before);
    }

    #[test]
    fn simplify_never_adds_anchors() {
        let mut s = art();
        s.execute("image.trace", json!({"preset": "6 Colors", "paths": 100})).unwrap();
        let r = s.execute("vector.simplify", json!({"level": 20})).unwrap();
        assert!(r["after"].as_u64() <= r["before"].as_u64(), "{r}");
    }

    #[test]
    fn bad_params_are_errors() {
        let mut s = art();
        for p in [json!({"preset": "nope"}), json!({"mode": 3}), json!({"colors": "x"}), json!({"fills": 1})] {
            assert!(s.execute("image.trace", p).is_err());
        }
        assert!(s.execute("vector.simplify", json!({})).is_err(), "nothing selected");
    }
}
