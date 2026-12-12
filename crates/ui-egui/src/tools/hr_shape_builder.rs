//! fork(vector-tools): the Shape Builder tool, as in Vector / Illustrator (UPSTREAM.md › Shape Builder tool).
//!
//! Works on the selected vector shapes, and on every shape of a Vector layer that is selected or
//! holds a selected shape. Hovering shows the region under the pointer (the shapes' filled areas
//! cut wherever they overlap). Dragging across regions merges them into one shape on release;
//! with Alt held the regions are deleted instead. Each drag is one `vector.shapeBuilder` (one
//! History step). The regions come from `vector.shapeBuilderRegions`, asked again only when the
//! document or the layer selection changes.

use std::sync::PoisonError;

use egui::{Color32, Modifiers, Pos2, Stroke};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::canvas::ToolEvent;
use crate::state::Tool;

struct Region {
    bounds: [f64; 4],
    rings: Vec<Vec<[f64; 2]>>,
}

impl Region {
    /// Even-odd point test over the flattened rings (outline and holes).
    fn contains(&self, p: [f64; 2]) -> bool {
        let [x0, y0, x1, y1] = self.bounds;
        if p[0] < x0 || p[0] > x1 || p[1] < y0 || p[1] > y1 {
            return false;
        }
        let mut inside = false;
        for ring in &self.rings {
            let n = ring.len();
            for i in 0..n {
                let (Some(a), Some(b)) = (ring.get(i), ring.get((i + 1) % n)) else { continue };
                if (a[1] > p[1]) != (b[1] > p[1]) {
                    let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                    if p[0] < x {
                        inside = !inside;
                    }
                }
            }
        }
        inside
    }
}

#[derive(Default)]
pub(crate) struct State {
    /// What the regions were asked for: document, revision and selected layers.
    key: String,
    regions: Vec<Region>,
    /// The drag so far, in document pixels, and whether it deletes.
    drag: Option<(Vec<[f64; 2]>, bool)>,
}


/// fork(vector-tools): the tool's state lives on the app (`PhotocraftApp::hr_shape_builder`), not in a global.
fn state(app: &PhotocraftApp) -> std::sync::MutexGuard<'_, State> {
    app.hr_shape_builder.lock().unwrap_or_else(PoisonError::into_inner)
}

fn parse(v: &Value) -> Vec<Region> {
    let Some(list) = v.get("regions").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|r| {
            let b: Vec<f64> = r.get("bounds")?.as_array()?.iter().filter_map(Value::as_f64).collect();
            let bounds = [*b.first()?, *b.get(1)?, *b.get(2)?, *b.get(3)?];
            let rings = r
                .get("rings")?
                .as_array()?
                .iter()
                .filter_map(|ring| {
                    let xs: Vec<f64> = ring.as_array()?.iter().filter_map(Value::as_f64).collect();
                    Some(xs.chunks_exact(2).map(|c| [c[0], c[1]]).collect::<Vec<_>>())
                })
                .filter(|ring: &Vec<[f64; 2]>| ring.len() >= 3)
                .collect();
            Some(Region { bounds, rings })
        })
        .collect()
}

/// Asks for the regions again when the document or the layer selection changed. Called each frame
/// while the tool is active.
pub(crate) fn refresh(app: &mut PhotocraftApp) {
    let key = match app.session.active() {
        Some(st) => format!("{:?}/{}/{:?}", st.doc.id, st.revision, st.selected_layers()),
        None => String::new(),
    };
    if state(app).key == key {
        return;
    }
    let regions = if key.is_empty() { Vec::new() } else { app.session.execute("vector.shapeBuilderRegions", json!({})).map(|v| parse(&v)).unwrap_or_default() };
    let mut st = state(app);
    st.key = key;
    st.regions = regions;
}

/// Canvas pointer events for the tool.
pub(crate) fn pointer(app: &mut PhotocraftApp, ev: ToolEvent, mods: Modifiers) {
    match ev {
        ToolEvent::Down { x, y, .. } => {
            refresh(app);
            if state(app).regions.is_empty() {
                app.ui.status = tl!("Shape Builder: select two or more overlapping vector shapes, or a Vector layer.").into();
                app.ui.status_error = true;
                return;
            }
            state(app).drag = Some((vec![[x, y]], mods.alt));
        }
        ToolEvent::Move { x, y, .. } => {
            if let Some((pts, erase)) = state(app).drag.as_mut() {
                pts.push([x, y]);
                *erase = mods.alt;
            }
        }
        ToolEvent::Up { x, y } => {
            let Some((mut pts, erase)) = state(app).drag.take() else { return };
            pts.push([x, y]);
            let erase = erase || mods.alt;
            let points: Vec<Value> = pts.iter().map(|p| json!([p[0], p[1]])).collect();
            if let Err(e) = app.run("vector.shapeBuilder", json!({ "points": points, "erase": erase })) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
    }
}

/// Fills a region in screen space with horizontal lines one device pixel apart (handles concave
/// outlines and holes, which egui's own polygon fill does not).
fn fill(painter: &egui::Painter, r: &Region, to_scr: &dyn Fn([f64; 2]) -> Pos2, color: Color32, alpha: f32) {
    let tint = color.gamma_multiply(alpha);
    let rings: Vec<Vec<Pos2>> = r.rings.iter().map(|ring| ring.iter().map(|q| to_scr(*q)).collect()).collect();
    let ys = rings.iter().flatten().map(|p| p.y);
    let (lo, hi) = ys.fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), y| (a.min(y), b.max(y)));
    if !lo.is_finite() || !hi.is_finite() {
        return;
    }
    let clip = painter.clip_rect();
    let px = 1.0 / painter.ctx().pixels_per_point();
    let mut y = lo.max(clip.top()) + px * 0.5;
    let mut xs: Vec<f32> = Vec::new();
    while y < hi.min(clip.bottom()) {
        xs.clear();
        for ring in &rings {
            let n = ring.len();
            for i in 0..n {
                let (Some(a), Some(b)) = (ring.get(i), ring.get((i + 1) % n)) else { continue };
                if (a.y > y) != (b.y > y) {
                    xs.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
                }
            }
        }
        xs.sort_by(f32::total_cmp);
        for pair in xs.chunks_exact(2) {
            painter.line_segment([Pos2::new(pair[0], y), Pos2::new(pair[1], y)], Stroke::new(px, tint));
        }
        y += px;
    }
    for ring in rings {
        painter.add(egui::Shape::closed_line(ring, Stroke::new(1.0, color)));
    }
}

/// The region under the pointer, or while dragging every region the drag crossed and the drag.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, to_scr: &dyn Fn([f64; 2]) -> Pos2, accent: Color32) {
    if app.ui.tool != Tool::ShapeBuilder {
        return;
    }
    let st = state(app);
    let erase = painter.ctx().input(|i| i.modifiers.alt);
    let delete = crate::hr_tokens::CUT;
    match &st.drag {
        Some((pts, held)) => {
            let color = if *held || erase { delete } else { accent };
            for r in st.regions.iter().filter(|r| pts.iter().any(|p| r.contains(*p))) {
                fill(painter, r, to_scr, color, 0.35);
            }
            let line: Vec<Pos2> = pts.iter().map(|p| to_scr(*p)).collect();
            painter.add(egui::Shape::line(line, Stroke::new(1.5, color)));
        }
        None => {
            if let Some(h) = app.hover_doc
                && let Some(r) = st.regions.iter().find(|r| r.contains(h))
            {
                fill(painter, r, to_scr, if erase { delete } else { accent }, 0.25);
            }
        }
    }
}
