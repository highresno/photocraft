//! fork(transform): the exact box of what a transform moves (UPSTREAM.md › Fixes from the full app
//! test). Layer bounds are whole pixels; a scale or turn about the centre of a rounded box moves a
//! shape or type a little each time (scaling to 10 % and back moved a shape 5 to 9 px). Shapes,
//! type and pixel layers that keep their original know their true outline: this box is measured
//! on that.

use kurbo::{CubicBez, ParamCurveExtrema as _, Point};
use photocraft_doc::vector::{Path, StrokeAlign};
use photocraft_doc::{Document, Layer, LayerContent, LayerId};
use photocraft_geom::Rect;

type Box4 = [f64; 4];

/// How far a true outline may lie from the layer's pixel bounds (rounding and antialiasing). Past
/// it the layer draws something else (a live effect, a cut-off path) and the pixels decide.
const SLACK: f64 = 2.0;

fn join(a: Option<Box4>, b: Box4) -> Option<Box4> {
    Some(a.map_or(b, |a| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]))
}

/// The box of the curves of `path` themselves, not of their handles.
fn path_box(path: &Path) -> Option<Box4> {
    let pt = |p: photocraft_geom::Point| Point::new(p.x, p.y);
    let mut out = None;
    for sp in &path.subpaths {
        let n = sp.knots.len();
        for (i, a) in sp.knots.iter().enumerate() {
            let last = i + 1 == n;
            let b = if last && !sp.closed { a } else { sp.knots.get((i + 1) % n.max(1)).unwrap_or(a) };
            let r = CubicBez::new(pt(a.anchor), pt(a.out_ctrl), pt(b.in_ctrl), pt(b.anchor));
            let r = if std::ptr::eq(a, b) && !sp.closed { kurbo::Rect::from_points(r.p0, r.p0) } else { r.bounding_box() };
            out = join(out, [r.x0, r.y0, r.x1, r.y1]);
        }
    }
    out
}

fn layer_box(doc: &Document, l: &Layer) -> Option<Box4> {
    if l.live_active() || l.frame.is_some() {
        return None;
    }
    match &l.content {
        LayerContent::Shape(sh) if !sh.has_soft_mask() => {
            let grow = sh.stroke.as_ref().map_or(0.0, |s| match s.align {
                StrokeAlign::Inside => 0.0,
                StrokeAlign::Center => f64::from(s.width) / 2.0,
                StrokeAlign::Outside => f64::from(s.width),
            });
            path_box(&sh.path).map(|[x0, y0, x1, y1]| [x0 - grow, y0 - grow, x1 + grow, y1 + grow])
        }
        LayerContent::Text(t) => path_box(&crate::type_extra_cmds::text_path(doc, t)),
        LayerContent::Raster(_) => {
            let (src, m) = crate::hr_xform::original(l)?;
            let b = photocraft_compose::bounds::content_bounds(src);
            let at = |x: i32, y: i32| {
                let (x, y) = (f64::from(x), f64::from(y));
                let w = m[6] * x + m[7] * y + m[8];
                [(m[0] * x + m[1] * y + m[2]) / w, (m[3] * x + m[4] * y + m[5]) / w]
            };
            [at(b.x0, b.y0), at(b.x1, b.y0), at(b.x1, b.y1), at(b.x0, b.y1)].iter().map(|p| [p[0], p[1], p[0], p[1]]).fold(None, join)
        }
        _ => None,
    }
}

/// The box of the layers `ids` (groups by what is in them), as exact as each layer knows it;
/// `frame`, their pixel bounds together, when there is a selection or nothing better.
pub fn exact_box_of(doc: &Document, ids: &[LayerId], frame: Rect) -> Box4 {
    let whole = [f64::from(frame.x0), f64::from(frame.y0), f64::from(frame.x1), f64::from(frame.y1)];
    if doc.selection.is_some() {
        return whole;
    }
    let mut out = None;
    let mut stack: Vec<&Layer> = ids.iter().filter_map(|id| doc.layer(*id)).collect();
    while let Some(l) = stack.pop() {
        if let Some(ch) = l.children().filter(|_| l.frame.is_none() && !l.live_active()) {
            stack.extend(ch);
            continue;
        }
        let b = super::whole_layer_bounds(doc, l);
        if b.is_empty() {
            continue;
        }
        let px = [f64::from(b.x0), f64::from(b.y0), f64::from(b.x1), f64::from(b.y1)];
        let exact = layer_box(doc, l).filter(|e| e.iter().zip(&px).all(|(e, p)| (e - p).abs() <= SLACK));
        out = join(out, exact.unwrap_or(px));
    }
    out.filter(|b| b[2] > b[0] && b[3] > b[1] && b.iter().zip(&whole).all(|(e, p)| (e - p).abs() <= SLACK)).unwrap_or(whole)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Session;
    use serde_json::json;

    #[test]
    fn scaling_a_shape_down_and_up_again_leaves_it_where_it_was() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 400, "height": 300})).unwrap();
        s.execute("shape.create", json!({"kind": "ellipse", "rect": [103.3, 81.7, 97.4, 61.1], "fill": "#ff0000"})).unwrap();
        let shape = |s: &Session| {
            let st = s.active().unwrap();
            match &st.doc.layer(st.active_layer.unwrap()).unwrap().content {
                LayerContent::Shape(sh) => path_box(&sh.path).unwrap(),
                c => panic!("{}", c.kind_name()),
            }
        };
        let before = shape(&s);
        for k in [10.0, 1000.0] {
            s.execute("edit.transform", json!({"scaleX": k, "scaleY": k})).unwrap();
        }
        for cmd in ["edit.transform.rotate90Cw", "edit.transform.rotate90Ccw"] {
            s.execute(cmd, json!({})).unwrap();
        }
        let after = shape(&s);
        assert!(before.iter().zip(&after).all(|(a, b)| (a - b).abs() < 0.05), "{before:?} {after:?}");
    }
}
