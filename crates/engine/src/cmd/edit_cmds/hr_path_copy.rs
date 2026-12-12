//! fork(vector-tools, smart-objects-io): Copy of a path as a vector shape (UPSTREAM.md › Copy and paste paths as vector shapes).
//!
//! `path.hrCopy {path, fill?, stroke?}` puts a path (the Work Path, a saved path, a vector mask or
//! the components selected on one) on the clipboard as one shape layer, the way Illustrator copies
//! a selected path as an object. Paste then lands it in place as a vector shape, inside the active
//! Vector layer when one is being worked in ([`super::paste_layers`]). The document is unchanged.

use photocraft_color::PixelFormat;
use photocraft_doc::{Layer, LayerContent, ShapeLayer};
use photocraft_geom::Rect;
use serde_json::{Value, json};

use super::{Clip, lift, scratch_doc};
use crate::{EngineError, Result, Session};

pub(super) const CMD: &str = "path.hrCopy";

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: CMD.into(), msg: msg.into() }
}

/// The path's control box on whole pixels, for a shape that paints nothing (no fill, no stroke).
fn control_rect(path: &photocraft_doc::Path) -> Option<Rect> {
    let (x0, y0, x1, y1) = path.control_bounds()?;
    let ok = |v: f64| v.is_finite() && v.abs() <= 1e7;
    if ![x0, y0, x1, y1].into_iter().all(ok) {
        return None;
    }
    let r = Rect::new(x0.floor() as i32, y0.floor() as i32, (x1.ceil() as i32).max(x0.floor() as i32 + 1), (y1.ceil() as i32).max(y0.floor() as i32 + 1));
    (!r.is_empty()).then_some(r)
}

pub(super) fn copy(s: &mut Session, p: &Value) -> Result<Value> {
    let path = crate::vector_cmds::parse_path(p.get("path").ok_or_else(|| bad("missing `path`"))?).map_err(bad)?;
    if !path.subpaths.iter().any(|sp| sp.knots.len() >= 2) {
        return Err(bad("the path has no segment to copy"));
    }
    let (fill, stroke) = crate::vector_cmds::new_fill_stroke(s, CMD, p)?;
    photocraft_vector::flatten::validate_shape(&path, stroke.as_ref()).map_err(bad)?;
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let canvas = d.doc.bounds();
    let mut copies = scratch_doc(&d.doc);
    let mut shape = ShapeLayer { path, fill, stroke, ..Default::default() };
    crate::vector_cmds::refresh_shape(&copies, &mut shape);
    let control = control_rect(&shape.path);
    copies.layers.push(Layer::new("Path", LayerContent::Shape(shape)));
    let area = copies.layers.iter().fold(Rect::EMPTY, |acc, l| {
        let b = photocraft_compose::layer_bounds(l, canvas);
        if acc.is_empty() { b } else { acc.union(&b) }
    });
    let area = if area.is_empty() { canvas } else { area };
    if (area.width() as u64).saturating_mul(area.height() as u64) > photocraft_compose::MAX_RENDER_PIXELS {
        return Err(bad("the path is too large to copy"));
    }
    let fmt = d.doc.pixel_format();
    let surface = photocraft_compose::composite_to_surface(&copies, area, PixelFormat::new(fmt.mode, fmt.sample, true), None);
    let clip = lift(&surface, None, area)?;
    // An unpainted path still has a place: its control box keeps Paste in place.
    let bounds = if clip.bounds.is_empty() { control.ok_or_else(|| bad("the path has no area"))? } else { clip.bounds };
    let (resolution, source) = (d.doc.resolution_dpi, d.doc.id);
    s.clipboard = Some(Clip { layers: Some(Box::new(copies)), bounds, resolution: Some(resolution), source: Some(source), board: None, ..clip });
    Ok(json!({"bounds": [bounds.x0, bounds.y0, bounds.width(), bounds.height()]}))
}

/// The command, registered from `hr_registry`.
pub(crate) fn specs() -> Vec<crate::commands::CommandSpec> {
    vec![crate::commands::CommandSpec {
        id: CMD,
        label: "Copy Path",
        menu: &[],
        shortcut: None,
        params: r#"{"path":{…path…},"fill":fill|null?=foreground,"stroke":stroke|null?=none} (the path goes on the clipboard as one vector shape; Paste lands it in place, inside the active Vector layer)"#,
        enabled: super::has_doc,
        journal: true,
        run: copy,
    }]
}
