//! fork(vector-panels): `vector.pathfinder`, Vector's Pathfinder on Photo's vector shapes (UPSTREAM.md › Merge
//! Shapes panel). Takes the selected vector shapes (a selected Vector layer stands for the shapes
//! in it), runs one Pathfinder operation with Vector's path engine (`vectorcraft-pathops`, copied
//! in `crates/hr-pathops`) and replaces them with the resulting shapes, each keeping the fill and
//! stroke of the shape it came from, in one History step.

use photocraft_doc::{Document, FillRule, Knot, Layer, LayerContent, LayerId, Path, PathOp, ShapeLayer, Subpath};
use serde_json::{Value, json};
use vectorcraft_geom::{Anchor, AnchorKind, PathData, Point, SubPath};
use vectorcraft_pathops as po;

use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, refresh_shape};
use crate::{EngineError, Result, Session};

const CMD: &str = "vector.pathfinder";

/// More shapes than one Pathfinder run takes (Vector's own planar map limits apply inside).
const MAX_SHAPES: usize = 500;

const OPS: &[(&str, po::PathfinderOp, &str)] = &[
    ("unite", po::PathfinderOp::Unite, "Unite"),
    ("minusFront", po::PathfinderOp::MinusFront, "Minus Front"),
    ("intersect", po::PathfinderOp::Intersect, "Intersect"),
    ("exclude", po::PathfinderOp::Exclude, "Exclude"),
    ("divide", po::PathfinderOp::Divide, "Divide"),
    ("trim", po::PathfinderOp::Trim, "Trim"),
    ("merge", po::PathfinderOp::Merge, "Merge"),
    ("crop", po::PathfinderOp::Crop, "Crop"),
    ("outline", po::PathfinderOp::Outline, "Outline"),
    ("minusBack", po::PathfinderOp::MinusBack, "Minus Back"),
];

fn pt(p: photocraft_geom::Point) -> Point {
    Point::new(p.x, p.y)
}

fn back(p: Point) -> photocraft_geom::Point {
    photocraft_geom::Point { x: p.x, y: p.y }
}

/// One of Photo's subpaths as Vector's, closed when `close` (a fill closes open subpaths).
fn to_vector(sp: &Subpath, close: bool) -> SubPath {
    let anchors = sp
        .knots
        .iter()
        .map(|k| Anchor { p: pt(k.anchor), h_in: pt(k.in_ctrl), h_out: pt(k.out_ctrl), kind: if k.smooth { AnchorKind::Smooth } else { AnchorKind::Corner } })
        .collect();
    SubPath::new(anchors, sp.closed || close)
}

fn from_vector(sp: &SubPath, op: PathOp) -> Subpath {
    let knots =
        sp.anchors.iter().map(|a| Knot { anchor: back(a.p), in_ctrl: back(a.h_in), out_ctrl: back(a.h_out), smooth: a.kind == AnchorKind::Smooth }).collect();
    Subpath { closed: sp.closed, knots, op }
}

fn rule(r: FillRule) -> vectorcraft_geom::FillRule {
    match r {
        FillRule::NonZero => vectorcraft_geom::FillRule::NonZero,
        FillRule::EvenOdd => vectorcraft_geom::FillRule::EvenOdd,
    }
}

/// The area a shape's path fills: its components folded in order with their operations, as
/// Photo draws it (`Path::components`, `Path::effective_op`).
pub(super) fn filled_area(path: &Path) -> Result<PathData> {
    let r = rule(path.fill_rule);
    let mut acc: Option<PathData> = None;
    for range in path.components() {
        let op = path.effective_op(range.start);
        let comp =
            PathData::new(path.subpaths.get(range.clone()).unwrap_or_default().iter().filter(|sp| sp.knots.len() >= 2).map(|sp| to_vector(sp, true)).collect());
        if comp.is_empty() {
            continue;
        }
        let comp = po::try_normalize(&comp, r).map_err(|e| bad(CMD, e.to_string()))?;
        acc = Some(match acc {
            None => comp,
            Some(a) => {
                let op = match op {
                    PathOp::Combine | PathOp::Join => po::BoolOp::Union,
                    PathOp::Subtract => po::BoolOp::Difference,
                    PathOp::Intersect => po::BoolOp::Intersect,
                    PathOp::Exclude => po::BoolOp::Xor,
                };
                po::try_boolean(&a, vectorcraft_geom::FillRule::NonZero, &comp, vectorcraft_geom::FillRule::NonZero, op, po::DEFAULT_PRECISION)
                    .map_err(|e| bad(CMD, e.to_string()))?
            }
        });
    }
    Ok(acc.unwrap_or_default())
}

/// Vector's result as one of Photo's paths: the first subpath combines and the rest join it,
/// filled even-odd, so holes stay holes whatever their winding. Open results (Outline) stay open.
pub(super) fn to_photo(pd: &PathData) -> Path {
    let subpaths = pd
        .subpaths
        .iter()
        .filter(|sp| sp.anchors.len() >= 2)
        .enumerate()
        .map(|(i, sp)| from_vector(sp, if i == 0 { PathOp::Combine } else { PathOp::Join }))
        .collect();
    Path { subpaths, fill_rule: FillRule::EvenOdd, inverted: false }
}

/// The selected vector shapes, bottom to top: a selected Vector layer gives the shapes in it.
fn targets(s: &Session) -> Result<Vec<LayerId>> {
    targets_for(s, CMD)
}

/// [`targets`], its errors named for `cmd`.
pub(super) fn targets_for(s: &Session, cmd: &str) -> Result<Vec<LayerId>> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let sel = d.selected_layers();
    let mut out = Vec::new();
    for (_, _, l) in d.doc.walk() {
        let picked = sel.contains(&l.id) || crate::hr_vector_layer::owner(&d.doc, l.id).is_some_and(|v| v != l.id && sel.contains(&v));
        // fork(vector-effects): shapes a live vector effect made are not the user's to combine (UPSTREAM.md › More live vector effects).
        if picked && matches!(l.content, LayerContent::Shape(_)) && !crate::cmd::hr_vector_fx::is_generated(l) && !out.contains(&l.id) {
            out.push(l.id);
        }
    }
    if out.len() > MAX_SHAPES {
        return Err(bad(cmd, format!("select at most {MAX_SHAPES} shapes")));
    }
    for id in &out {
        let locks = d.doc.effective_locks(*id);
        if locks.all || locks.pixels {
            return Err(bad(cmd, "a selected shape is locked"));
        }
    }
    Ok(out)
}

pub(super) fn shape_of(doc: &Document, id: LayerId) -> Result<(String, ShapeLayer)> {
    let l = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    match &l.content {
        LayerContent::Shape(sh) => Ok((l.name.clone(), sh.clone())),
        _ => Err(bad(CMD, format!("layer {} is not a vector shape", id.0))),
    }
}

/// How many shapes an operation needs: Divide and Outline work on one shape too (Vector).
pub fn minimum_operands(op: &str) -> usize {
    if matches!(op, "outline" | "divide") { 1 } else { 2 }
}

/// Pathfinder Options (Vector's panel menu): `precision` (pt, 0.001 to 100), `removeRedundantPoints`,
/// `removeUnpainted` (Divide and Outline leave out the pieces of shapes with no fill).
fn options(p: &Value) -> Result<(f64, bool, bool)> {
    let precision = match p.get("precision") {
        None | Some(Value::Null) => po::DEFAULT_PRECISION,
        Some(v) => v.as_f64().filter(|v| v.is_finite() && (0.001..=100.0).contains(v)).ok_or_else(|| bad(CMD, "`precision` must be between 0.001 and 100"))?,
    };
    let flag = |k: &str| -> Result<bool> {
        match p.get(k) {
            None | Some(Value::Null) => Ok(false),
            Some(v) => v.as_bool().ok_or_else(|| bad(CMD, format!("`{k}` must be true or false"))),
        }
    };
    Ok((precision, flag("removeRedundantPoints")?, flag("removeUnpainted")?))
}

fn pathfinder(s: &mut Session, p: &Value) -> Result<Value> {
    let _linked = super::hr_linked::scope(super::hr_linked::Mode::Detach); // fork(vector-tools): UPSTREAM.md › Linked Duplicate
    let name = p.get("op").and_then(Value::as_str).ok_or_else(|| bad(CMD, "missing `op`"))?;
    let &(_, op, label) = OPS.iter().find(|(n, _, _)| *n == name).ok_or_else(|| bad(CMD, format!("unknown `op` \"{name}\"")))?;
    let (precision, remove_redundant, remove_unpainted) = options(p)?;
    let ids = targets(s)?;
    if ids.len() < minimum_operands(name) {
        return Err(bad(CMD, "select two or more vector shapes, or a Vector layer holding them"));
    }
    // Trim, Merge and Crop remove strokes (Vector, as Illustrator documents it).
    let drop_strokes = matches!(op, po::PathfinderOp::Trim | po::PathfinderOp::Merge | po::PathfinderOp::Crop);
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    let mut sources: Vec<(String, ShapeLayer)> = Vec::with_capacity(ids.len());
    let mut shapes = Vec::with_capacity(ids.len());
    for id in &ids {
        let (layer_name, mut sh) = shape_of(doc, *id)?;
        if drop_strokes {
            sh.stroke = None;
        }
        // Shapes with the same paint share a key, so Merge joins touching shapes of one colour
        // (Vector keys its operands by style).
        let key = match sources.iter().position(|(_, o)| o.fill == sh.fill && o.stroke == sh.stroke) {
            Some(k) => k,
            None => sources.len(),
        };
        shapes.push(po::Shape::new(filled_area(&sh.path)?, vectorcraft_geom::FillRule::NonZero, key as u64));
        sources.push((layer_name, sh));
    }
    let mut results = po::try_pathfinder_with(op, &shapes, precision).map_err(|e| bad(CMD, e.to_string()))?;
    if remove_unpainted && matches!(op, po::PathfinderOp::Divide | po::PathfinderOp::Outline) {
        results.retain(|r| usize::try_from(r.key).ok().and_then(|k| sources.get(k)).is_some_and(|(_, sh)| sh.fill.is_some()));
    }
    if remove_redundant {
        for r in &mut results {
            r.path = po::remove_redundant_points(&r.path, precision);
        }
    }
    let outline = op == po::PathfinderOp::Outline;
    let mut made: Vec<(String, ShapeLayer)> = Vec::new();
    for r in &results {
        let Some((layer_name, src)) = usize::try_from(r.key).ok().and_then(|k| sources.get(k)) else { continue };
        let path = to_photo(&r.path);
        if path.subpaths.is_empty() {
            continue;
        }
        let mut sh = ShapeLayer { path, live: None, cache: None, psd_raw: None, ..src.clone() };
        if outline {
            // Outline gives the edges: stroked in the shape's fill (Illustrator), unfilled.
            let paint = src.fill.clone().or_else(|| src.stroke.as_ref().map(|st| st.paint.clone()));
            let mut stroke = src.stroke.clone().unwrap_or_default();
            if let Some(paint) = paint {
                stroke.paint = paint;
            }
            stroke.width = stroke.width.max(1.0);
            sh.fill = None;
            sh.stroke = Some(stroke);
        }
        photocraft_vector::flatten::validate_shape(&sh.path, sh.stroke.as_ref()).map_err(|e| bad(CMD, e))?;
        made.push((layer_name.clone(), sh));
    }
    if made.is_empty() {
        return Err(bad(CMD, format!("{label} leaves nothing of the selected shapes")));
    }
    let top = *ids.last().ok_or_else(|| bad(CMD, "nothing selected"))?;
    let new_ids = s.edit(label, |doc, active| {
        let snapshot = doc.clone();
        let mut below = top;
        let mut new_ids = Vec::with_capacity(made.len());
        for (layer_name, mut sh) in made {
            refresh_shape(&snapshot, &mut sh);
            let id = doc.insert_above(Some(below), Layer::new(layer_name, LayerContent::Shape(sh)));
            new_ids.push(id);
            below = id;
        }
        for id in &ids {
            doc.remove(*id);
        }
        *active = new_ids.last().copied();
        Ok(new_ids)
    })?;
    crate::layer_multi_cmds::reselect(s, new_ids.clone(), new_ids.last().copied());
    Ok(json!({"op": name, "layers": new_ids.iter().map(|id| id.0).collect::<Vec<_>>()}))
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Pathfinder",
        menu: &[],
        shortcut: None,
        params: r#"{"op":"unite"|"minusFront"|"intersect"|"exclude"|"divide"|"trim"|"merge"|"crop"|"outline"|"minusBack","precision":num?,"removeRedundantPoints":bool?,"removeUnpainted":bool?} (the selected vector shapes, or the shapes in a selected Vector layer; two or more, one for divide/outline; Trim, Merge and Crop drop strokes) → {op,layers:[ids of the resulting shapes]}"#,
        enabled: has_doc,
        run: pathfinder,
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn two_rects() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
        let a = s.execute("shape.create", json!({"rect": [10, 10, 90, 90], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap();
        let b = s.execute("shape.create", json!({"rect": [60, 60, 90, 90], "fill": "#808080"})).unwrap()["layer"].as_u64().unwrap();
        s.execute("layer.select", json!({"layer": a})).unwrap();
        s.execute("layer.select", json!({"layer": b, "mode": "add"})).unwrap();
        s
    }

    #[test]
    fn divide_makes_three_pieces_and_undo_brings_back_two() {
        let mut s = two_rects();
        let before = s.active().unwrap().doc.walk().len();
        let r = s.execute("vector.pathfinder", json!({"op": "divide"})).unwrap();
        assert_eq!(r["layers"].as_array().map(Vec::len), Some(3));
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.active().unwrap().doc.walk().len(), before);
    }

    #[test]
    fn bad_params_are_errors() {
        let mut s = two_rects();
        for p in [json!({}), json!({"op": 3}), json!({"op": "nope"}), json!(null)] {
            assert!(s.execute("vector.pathfinder", p).is_err());
        }
    }
}
