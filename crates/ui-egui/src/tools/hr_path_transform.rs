//! fork(vector-tools): UPSTREAM.md › Free Transform Path box on selected anchors
//!
//! Free Transform Path the way Magnus's Vector app (Illustrator) does it: the canvas menu's Free
//! Transform Path opens the on-canvas box (never the numeric dialog), from the Pen too, and when
//! only some anchors are selected the box frames just those and moves just those (each with its
//! handles), committed as one `path.transformAnchors` step. Enter / OK commits, Esc cancels, as
//! for every Free Transform box.

use photocraft_doc::vector::Path;
use photocraft_geom::Point;
use serde_json::Value;

use crate::PhotocraftApp;
use crate::direct_select::PathRef;

/// The selected anchors the box should move, or `None` when nothing (or everything) on `path` is
/// selected, so the whole path transforms as before (a live shape then stays live).
pub(crate) fn selected_subset(app: &PhotocraftApp, target: PathRef, path: &Path) -> Option<Vec<[usize; 2]>> {
    let ds = &app.ui.direct_selection;
    if ds.anchors.is_empty() || ds.drag.is_some() || ds.target != Some(target) || !crate::direct_select::still_valid_for_transform(app, ds) {
        return None;
    }
    let mut anchors: Vec<[usize; 2]> = ds.anchors.iter().copied().filter(|[s, k]| path.subpaths.get(*s).is_some_and(|sp| *k < sp.knots.len())).collect();
    anchors.sort_unstable();
    anchors.dedup();
    let total: usize = path.subpaths.iter().map(|sp| sp.knots.len()).sum();
    (!anchors.is_empty() && anchors.len() < total).then_some(anchors)
}

/// The anchors a box session moves (its `path.transform` params carry them).
pub(crate) fn anchors_of(params: &Value) -> Option<Vec<[usize; 2]>> {
    params.get("anchors")?.as_array()?.iter().map(|a| Some([usize::try_from(a.get(0)?.as_u64()?).ok()?, usize::try_from(a.get(1)?.as_u64()?).ok()?])).collect()
}

/// Bounds of the selected anchors (the box frames the points, as in Illustrator).
pub(crate) fn anchor_bounds(path: &Path, anchors: &[[usize; 2]]) -> Option<(f64, f64, f64, f64)> {
    let mut it = anchors.iter().filter_map(|[s, k]| path.subpaths.get(*s)?.knots.get(*k)).map(|k| k.anchor);
    let first = it.next()?;
    Some(it.fold((first.x, first.y, first.x, first.y), |(x0, y0, x1, y1), p| (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y))))
}

/// `path` with only `anchors` (and their handles) sent through `f`: the box's live preview.
pub(crate) fn map_anchors(path: &Path, anchors: &[[usize; 2]], f: impl Fn(Point) -> Point) -> Path {
    let mut out = path.clone();
    for [s, k] in anchors {
        if let Some(knot) = out.subpaths.get_mut(*s).and_then(|sp| sp.knots.get_mut(*k)) {
            knot.anchor = f(knot.anchor);
            knot.in_ctrl = f(knot.in_ctrl);
            knot.out_ctrl = f(knot.out_ctrl);
        }
    }
    out
}

/// The canvas menu's Free Transform Path: the on-canvas box on the path the menu is about,
/// whichever path tool opened it.
pub(crate) fn begin_from_menu(app: &mut PhotocraftApp, ctx: &egui::Context) -> Result<(), String> {
    if app.ui.transform.is_some() {
        return Ok(());
    }
    crate::transform_tool::begin_path_any_tool(app, ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::vector::Subpath;

    fn square() -> Path {
        Path { subpaths: vec![Subpath::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)])], ..Default::default() }
    }

    #[test]
    fn only_selected_anchors_move() {
        let p = square();
        let moved = map_anchors(&p, &[[0, 1], [0, 2]], |q| Point::new(q.x * 2.0, q.y));
        assert_eq!(moved.subpaths[0].knots[0].anchor, p.subpaths[0].knots[0].anchor, "unselected stays");
        assert!(moved.subpaths[0].knots[1].anchor.x > p.subpaths[0].knots[1].anchor.x, "selected moves");
        assert_eq!(anchor_bounds(&p, &[[0, 1], [0, 2]]), Some((10.0, 0.0, 10.0, 10.0)));
        assert_eq!(anchors_of(&serde_json::json!({"anchors": [[0, 1], [0, 2]]})), Some(vec![[0, 1], [0, 2]]));
    }
}
