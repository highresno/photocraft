//! fork(vector-tools): the Shape Builder, Vector's (Illustrator's) way of merging and deleting the areas where
//! vector shapes overlap (UPSTREAM.md › Shape Builder tool). The shapes it works on are the
//! selected vector shapes, and every shape of a Vector layer that is selected or holds a selected
//! shape. Their filled areas are cut into regions wherever coverage changes (Vector's planar
//! arrangement, `vectorcraft-pathops`).
//!
//! - `vector.shapeBuilderRegions`: the regions as flattened outlines, for the tool's hover.
//! - `vector.shapeBuilder {points, erase}`: the regions the drag crossed are cut out of every
//!   shape and, unless `erase`, become one new shape with the look of the shape on top where the
//!   drag started, directly above it. One History step.

use photocraft_doc::{Layer, LayerContent, LayerId, ShapeLayer};
use serde_json::{Value, json};
use vectorcraft_geom::{FillRule, PathData, Point, Rect};
use vectorcraft_pathops as po;

use super::hr_pathfinder_cmds::{filled_area, shape_of, targets_for, to_photo};
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, refresh_shape};
use crate::{EngineError, Result, Session};

const CMD: &str = "vector.shapeBuilder";
const REGIONS: &str = "vector.shapeBuilderRegions";

/// More regions than the Shape Builder offers (beyond this a hover would take too long).
const MAX_REGIONS: usize = 2000;
/// Most drag points taken, after filling in the gaps between them.
const MAX_SAMPLES: usize = 20_000;

/// The shapes and their regions.
struct Built {
    ids: Vec<LayerId>,
    sources: Vec<(String, ShapeLayer)>,
    areas: Vec<PathData>,
    shapes: Vec<po::Shape>,
    regions: Vec<(po::Region, Rect)>,
}

/// The selected shapes, widened to every shape of the Vector layers involved, bottom to top.
fn targets(s: &Session, cmd: &str) -> Result<Vec<LayerId>> {
    let picked = targets_for(s, cmd)?;
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let owners: Vec<LayerId> = picked.iter().filter_map(|id| crate::hr_vector_layer::owner(&d.doc, *id)).collect();
    let mut out = Vec::new();
    for (_, _, l) in d.doc.walk() {
        // fork(vector-effects): not the shapes a live vector effect made (UPSTREAM.md › More live vector effects).
        if !matches!(l.content, LayerContent::Shape(_)) || crate::cmd::hr_vector_fx::is_generated(l) {
            continue;
        }
        let in_owner = crate::hr_vector_layer::owner(&d.doc, l.id).is_some_and(|v| owners.contains(&v));
        if picked.contains(&l.id) || in_owner {
            let locks = d.doc.effective_locks(l.id);
            if locks.all || locks.pixels {
                continue;
            }
            out.push(l.id);
        }
    }
    if out.is_empty() {
        return Err(bad(cmd, "select vector shapes, or a Vector layer holding them"));
    }
    if out.len() > 500 {
        return Err(bad(cmd, "select at most 500 shapes"));
    }
    Ok(out)
}

fn build(s: &Session, cmd: &str) -> Result<Built> {
    let ids = targets(s, cmd)?;
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    let mut sources = Vec::with_capacity(ids.len());
    let mut areas = Vec::with_capacity(ids.len());
    let mut shapes = Vec::with_capacity(ids.len());
    for (i, id) in ids.iter().enumerate() {
        let (name, sh) = shape_of(doc, *id)?;
        let area = filled_area(&sh.path)?;
        shapes.push(po::Shape::new(area.clone(), FillRule::NonZero, i as u64));
        areas.push(area);
        sources.push((name, sh));
    }
    let regions = po::regions_within(&shapes, MAX_REGIONS).ok_or_else(|| bad(cmd, "the shapes overlap in too many regions"))?;
    let regions = regions
        .into_iter()
        .filter_map(|r| {
            let bb = r.path.bounds()?;
            Some((r, bb))
        })
        .collect();
    Ok(Built { ids, sources, areas, shapes, regions })
}

fn points(p: &Value) -> Result<Vec<Point>> {
    let list = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(CMD, "missing points [[x,y]…]"))?;
    let mut out: Vec<Point> = Vec::new();
    for q in list {
        let x = q.get(0).and_then(Value::as_f64);
        let y = q.get(1).and_then(Value::as_f64);
        let (Some(x), Some(y)) = (x, y) else { return Err(bad(CMD, "points must be [x,y] pairs")) };
        if !x.is_finite() || !y.is_finite() {
            return Err(bad(CMD, "points must be finite"));
        }
        let next = Point::new(x, y);
        // Fill in the gaps of a fast drag, one point per pixel.
        if let Some(last) = out.last().copied() {
            let steps = (last.distance(next).ceil() as usize).min(MAX_SAMPLES);
            for k in 1..steps {
                out.push(last.lerp(next, k as f64 / steps as f64));
            }
        }
        out.push(next);
        if out.len() > MAX_SAMPLES {
            return Err(bad(CMD, "the drag is too long"));
        }
    }
    if out.is_empty() {
        return Err(bad(CMD, "points must not be empty"));
    }
    Ok(out)
}

fn region_at(regions: &[(po::Region, Rect)], q: Point) -> Option<usize> {
    // Regions do not overlap, so the first one under the point is the one.
    regions.iter().position(|(r, bb)| bb.contains(q) && r.contains(q))
}

fn shape_builder(s: &mut Session, p: &Value) -> Result<Value> {
    let _linked = super::hr_linked::scope(super::hr_linked::Mode::Detach); // fork(vector-tools): UPSTREAM.md › Linked Duplicate
    let pts = points(p)?;
    let erase = p.get("erase").and_then(Value::as_bool).unwrap_or(false);
    let b = build(s, CMD)?;
    let mut touched: Vec<usize> = pts.iter().filter_map(|q| region_at(&b.regions, *q)).collect();
    touched.sort_unstable();
    touched.dedup();
    if touched.is_empty() {
        return Err(bad(CMD, "no region under the pointer"));
    }
    let faces: Vec<&po::Region> = touched.iter().filter_map(|&i| b.regions.get(i).map(|(r, _)| r)).collect();
    let merged = po::FaceMerger::new(&b.shapes).merge(&faces);
    // Every shape that covers a touched region loses it.
    let mut rests: Vec<Option<PathData>> = Vec::with_capacity(b.ids.len());
    for (i, area) in b.areas.iter().enumerate() {
        let hit = faces.iter().any(|r| r.sources.contains(&i));
        rests.push(if hit {
            Some(
                po::try_boolean(area, FillRule::NonZero, &merged, FillRule::NonZero, po::BoolOp::Difference, po::DEFAULT_PRECISION)
                    .map_err(|e| bad(CMD, e.to_string()))?,
            )
        } else {
            None
        });
    }
    // The merged shape looks like the shape on top where the drag started (else where it ended).
    let top_at = |q: &Point| region_at(&b.regions, *q).and_then(|k| b.regions.get(k)).and_then(|(r, _)| r.top());
    let style = pts.first().and_then(top_at).or_else(|| pts.last().and_then(top_at)).or_else(|| faces.first().and_then(|r| r.top()));
    let made = match style.and_then(|k| b.sources.get(k).map(|src| (k, src))) {
        Some((k, (name, src))) if !erase && !merged.is_empty() => {
            let path = to_photo(&merged);
            photocraft_vector::flatten::validate_shape(&path, src.stroke.as_ref()).map_err(|e| bad(CMD, e))?;
            let id = b.ids.get(k).copied().ok_or_else(|| bad(CMD, "no shape"))?;
            Some((id, name.clone(), ShapeLayer { path, live: None, cache: None, psd_raw: None, ..src.clone() }))
        }
        _ => None,
    };
    let kept_selection = {
        let d = s.active().ok_or(EngineError::NoDocument)?;
        let sel = d.selected_layers();
        sel.iter().any(|id| d.doc.layer(*id).is_some_and(|l| !matches!(l.content, LayerContent::Shape(_)))).then_some(sel)
    };
    let label = if erase { "Shape Builder Delete" } else { "Shape Builder" };
    let ids = b.ids.clone();
    let (survivors, merged_id) = s.edit(label, |doc, active| {
        let snapshot = doc.clone();
        let merged_id = match made {
            Some((above, name, mut sh)) => {
                refresh_shape(&snapshot, &mut sh);
                Some(doc.insert_above(Some(above), Layer::new(name, LayerContent::Shape(sh))))
            }
            None => None,
        };
        let mut survivors = Vec::new();
        for (id, rest) in ids.iter().zip(rests) {
            match rest {
                None => survivors.push(*id),
                Some(rest) => {
                    let path = to_photo(&rest);
                    if path.subpaths.is_empty() {
                        doc.remove(*id);
                        continue;
                    }
                    if let Some(l) = doc.layer_mut(*id)
                        && let LayerContent::Shape(sh) = &mut l.content
                    {
                        sh.path = path;
                        sh.live = None;
                        sh.psd_raw = None;
                        refresh_shape(&snapshot, sh);
                    }
                    survivors.push(*id);
                }
            }
        }
        survivors.extend(merged_id);
        if active.is_some_and(|a| doc.layer(a).is_none()) {
            *active = survivors.last().copied();
        }
        Ok((survivors, merged_id))
    })?;
    match kept_selection {
        Some(sel) => {
            let last = sel.last().copied();
            crate::layer_multi_cmds::reselect(s, sel, last);
        }
        None => crate::layer_multi_cmds::reselect(s, survivors.clone(), merged_id.or(survivors.last().copied())),
    }
    Ok(json!({
        "regions": touched.len(),
        "merged": merged_id.map(|m| m.0),
        "layers": survivors.iter().map(|id| id.0).collect::<Vec<_>>(),
    }))
}

/// The regions as rings of points (each region's outline and holes), flattened to a quarter pixel.
fn shape_builder_regions(s: &mut Session, _p: &Value) -> Result<Value> {
    let b = build(s, REGIONS)?;
    let regions: Vec<Value> = b
        .regions
        .iter()
        .map(|(r, bb)| {
            let mut rings: Vec<Vec<f64>> = Vec::new();
            vectorcraft_geom::flatten(r.path.to_bezpath(), 0.25, |el| match el {
                vectorcraft_geom::PathEl::MoveTo(q) => rings.push(vec![q.x, q.y]),
                vectorcraft_geom::PathEl::LineTo(q) => {
                    if let Some(ring) = rings.last_mut() {
                        ring.extend([q.x, q.y]);
                    }
                }
                _ => {}
            });
            let top = r.top().and_then(|k| b.ids.get(k)).map(|id| id.0);
            json!({ "bounds": [bb.x0, bb.y0, bb.x1, bb.y1], "rings": rings, "top": top })
        })
        .collect();
    Ok(json!({ "regions": regions, "shapes": b.ids.iter().map(|id| id.0).collect::<Vec<_>>() }))
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: CMD,
            label: "Shape Builder",
            params: r#"{"points":[[x,y],…],"erase"?:bool} (document pixels; the selected vector shapes and the shapes of the Vector layers involved) → {regions,merged,layers}"#,
            menu: &[],
            shortcut: None,
            enabled: has_doc,
            run: shape_builder,
            journal: true,
        },
        CommandSpec {
            id: REGIONS,
            label: "Shape Builder Regions",
            params: r#"{} → {regions:[{bounds,rings:[[x0,y0,x1,y1,…]],top}],shapes}"#,
            menu: &[],
            shortcut: None,
            enabled: has_doc,
            run: shape_builder_regions,
            journal: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    fn two_rects() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
        let a = s.execute("shape.create", json!({"rect": [20, 20, 80, 80], "fill": "#000000"})).unwrap()["layer"].as_u64().unwrap();
        let b = s.execute("shape.create", json!({"rect": [60, 60, 80, 80], "fill": "#808080"})).unwrap()["layer"].as_u64().unwrap();
        s.execute("layer.select", json!({"layer": a})).unwrap();
        s.execute("layer.select", json!({"layer": b, "mode": "add"})).unwrap();
        s
    }

    #[test]
    fn dragging_across_merges_regions_and_erasing_removes_one() {
        let mut s = two_rects();
        let n = s.execute("vector.shapeBuilderRegions", json!({})).unwrap()["regions"].as_array().unwrap().len();
        assert!(n >= 3);
        let r = s.execute("vector.shapeBuilder", json!({"points": [[30, 30], [120, 120]]})).unwrap();
        assert!(r["merged"].is_u64());
        let mut s = two_rects();
        s.execute("vector.shapeBuilder", json!({"points": [[80, 80]], "erase": true})).unwrap();
        let after = s.execute("vector.shapeBuilderRegions", json!({})).unwrap()["regions"].as_array().unwrap().len();
        assert!(after < n);
    }

    #[test]
    fn bad_params_are_errors() {
        let mut s = two_rects();
        assert!(s.execute("vector.shapeBuilder", json!({})).is_err());
        assert!(s.execute("vector.shapeBuilder", json!({"points": [[1e300, "x"]]})).is_err());
        assert!(s.execute("vector.shapeBuilder", json!({"points": [[190, 190]]})).is_err());
    }
}
