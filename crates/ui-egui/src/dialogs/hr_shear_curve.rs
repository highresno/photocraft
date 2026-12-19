//! fork(pixel-effects): Shear's curve editor (UPSTREAM.md › Effect fixes from the 2026-12-15
//! rating). Shear moves each row sideways by a curve through `points` (`[t, offset]`, t 0 at the
//! top to 1 at the bottom, offset in half-widths, -1..1). The curve was only reachable as stored
//! data; this draws it as a tall box like Photoshop's: drag a point, click the line to add one,
//! right-click or double-click a point to remove it (the top and bottom ones stay).

use egui::{Pos2, Sense, Stroke, vec2};
use serde_json::{Map, Value, json};

use crate::theme::Tokens;

/// Shear's command id.
pub(crate) const SHEAR: &str = "filter.distort.shear";
/// Most points a curve keeps.
pub(crate) const MAX_POINTS: usize = 16;
/// How near (points) a press must be to grab a point.
const GRAB: f32 = 8.0;

/// The curve's points as the filter reads them, or its default (straight down the middle; a
/// stored `amount` bends it as Shear's `amount` does).
pub(crate) fn points(f: &Map<String, Value>) -> Vec<[f32; 2]> {
    let stored: Option<Vec<[f32; 2]>> = f.get("points").and_then(Value::as_array).map(|a| {
        a.iter()
            .filter_map(|p| {
                let p = p.as_array()?;
                Some([p.first()?.as_f64()? as f32, p.get(1)?.as_f64()? as f32])
            })
            .filter(|p| p.iter().all(|v| v.is_finite()))
            .collect()
    });
    match stored.filter(|v| v.len() >= 2) {
        Some(v) => v,
        None => {
            let a = f.get("amount").and_then(Value::as_f64).unwrap_or(0.0).clamp(-100.0, 100.0) as f32 / 100.0;
            vec![[0.0, 0.0], [0.5, a], [1.0, 0.0]]
        }
    }
}

pub(crate) fn store(f: &mut Map<String, Value>, mut pts: Vec<[f32; 2]>) {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    // Rounded as f64, so the stored numbers read as typed (0.4, not 0.4000000059604645).
    let round = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
    f.insert("points".into(), json!(pts.iter().map(|p| [round(p[0].clamp(0.0, 1.0)), round(p[1].clamp(-1.0, 1.0))]).collect::<Vec<_>>()));
}

/// The editor row.
pub(crate) fn row(ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let t = Tokens::get(ui.ctx());
    let w = ui.available_width().clamp(120.0, 220.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w * 1.2), Sense::click_and_drag());
    let to_screen = |p: [f32; 2]| Pos2::new(rect.center().x + p[1] * rect.width() / 2.0, rect.top() + p[0] * rect.height());
    let to_curve = |s: Pos2| [((s.y - rect.top()) / rect.height()).clamp(0.0, 1.0), ((s.x - rect.center().x) / (rect.width() / 2.0)).clamp(-1.0, 1.0)];
    let mut pts = points(f);
    let id = resp.id.with("held");
    let near = |pts: &[[f32; 2]], at: Pos2| {
        pts.iter().enumerate().map(|(i, p)| (i, to_screen(*p).distance(at))).filter(|(_, d)| *d <= GRAB).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    };
    let ends = |pts: &[[f32; 2]], i: usize| {
        let (lo, hi) = pts.iter().enumerate().fold((0, 0), |(lo, hi), (j, p)| (if p[0] < pts[lo][0] { j } else { lo }, if p[0] > pts[hi][0] { j } else { hi }));
        i == lo || i == hi
    };
    let mut changed = false;
    if resp.drag_started()
        && let Some(at) = resp.interact_pointer_pos()
    {
        let held = match near(&pts, at) {
            Some(i) => Some(i),
            None if pts.len() < MAX_POINTS => {
                pts.push(to_curve(at));
                changed = true;
                Some(pts.len() - 1)
            }
            None => None,
        };
        ui.data_mut(|d| d.insert_temp(id, held));
    }
    if resp.dragged()
        && let (Some(Some(i)), Some(at)) = (ui.data(|d| d.get_temp::<Option<usize>>(id)), resp.interact_pointer_pos())
        && let Some(p) = pts.get_mut(i)
    {
        let c = to_curve(at);
        // The top and bottom points slide only sideways, so the curve keeps covering every row.
        *p = if p[0] <= 0.0 || p[0] >= 1.0 { [p[0], c[1]] } else { [c[0].clamp(0.001, 0.999), c[1]] };
        changed = true;
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<Option<usize>>(id));
    }
    if resp.clicked()
        && let Some(at) = resp.interact_pointer_pos()
        && near(&pts, at).is_none()
        && pts.len() < MAX_POINTS
    {
        pts.push(to_curve(at));
        changed = true;
    }
    if (resp.secondary_clicked() || resp.double_clicked())
        && let Some(at) = resp.interact_pointer_pos()
        && let Some(i) = near(&pts, at)
        && !ends(&pts, i)
    {
        pts.remove(i);
        changed = true;
    }
    if changed {
        store(f, pts.clone());
    }
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, t.radius_sm, t.field);
    painter.rect_stroke(rect, t.radius_sm, Stroke::new(1.0, t.field_border), egui::StrokeKind::Inside);
    for k in 1..4 {
        let y = rect.top() + rect.height() * k as f32 / 4.0;
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0, t.separator));
    }
    painter.line_segment([Pos2::new(rect.center().x, rect.top()), Pos2::new(rect.center().x, rect.bottom())], Stroke::new(1.0, t.separator));
    let steps = 64;
    let line: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let ty = i as f32 / steps as f32;
            to_screen([ty, photocraft_algo::shear_curve_at(&pts, ty)])
        })
        .collect();
    painter.add(egui::Shape::line(line, Stroke::new(1.5, t.text)));
    for p in &pts {
        let c = to_screen(*p);
        painter.circle_filled(c, 3.5, t.accent);
        painter.circle_stroke(c, 3.5, Stroke::new(1.0, t.card));
    }
    resp.on_hover_text(tl!("Drag a point; click the line to add one; right-click a point to remove it."));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_amount_without_points_shows_its_bend_and_stores_tidily() {
        let mut f = Map::new();
        f.insert("amount".into(), json!(-50));
        let pts = points(&f);
        assert_eq!(pts.len(), 3);
        assert!(pts[1][1] < 0.0);
        store(&mut f, vec![[1.0, 0.2], [0.0, 3.0], [0.4, -0.1234]]);
        let stored = &f["points"];
        assert_eq!(stored[0], json!([0.0, 1.0]), "sorted top first, offset clamped");
        assert_eq!(stored[1], json!([0.4, -0.123]));
    }
}
