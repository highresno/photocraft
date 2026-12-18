//! fork(guides-fields-text): draws a document's Grid overlays on each artboard (UPSTREAM.md › Grid
//! overlays): the divided grid, the aspect-ratio frame with the outside dimmed, safe and social
//! zones, the template image and the composition guides (the Crop tool's geometry,
//! `crop_overlay::guides`, so both always agree). Screen only: nothing here reaches pixels or
//! exports. The data is `Document::hr_overlays`; the popout that edits it is
//! `panels/hr_overlays_popout.rs`.

use egui::{Color32, Painter, Pos2, Shape, Stroke, pos2};
use photocraft_doc::Document;
use photocraft_doc::hr_overlays::{GridMode, Overlays};

use crate::canvas::ViewXform;
use crate::crop_overlay::{CropOverlay, Polyline};

/// A document-pixel rectangle `[x0, y0, x1, y1]`.
type DRect = [f32; 4];

fn color(rgb: [u8; 3], alpha: f32) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2]).gamma_multiply(alpha.clamp(0.0, 1.0))
}

/// The largest `ratio` (w, h) rectangle centred in `r`.
pub fn frame_in(r: DRect, ratio: [f32; 2]) -> DRect {
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    if !(w > 0.0 && h > 0.0 && ratio[0] > 0.0 && ratio[1] > 0.0) {
        return r;
    }
    let want = ratio[0] / ratio[1];
    let (fw, fh) = if w / h > want { (h * want, h) } else { (w, w / want) };
    let (cx, cy) = ((r[0] + r[2]) * 0.5, (r[1] + r[3]) * 0.5);
    [cx - fw * 0.5, cy - fh * 0.5, cx + fw * 0.5, cy + fh * 0.5]
}

/// `r` shrunk to `pct` percent of its width and height around its centre.
fn inset(r: DRect, pct: f32) -> DRect {
    let k = (1.0 - pct.clamp(0.0, 100.0) / 100.0) * 0.5;
    let (dx, dy) = ((r[2] - r[0]) * k, (r[3] - r[1]) * k);
    [r[0] + dx, r[1] + dy, r[2] - dx, r[3] - dy]
}

/// Whether `r` is (close to) 9:16, where the social zones apply.
pub fn is_vertical_video(r: DRect) -> bool {
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    h > 0.0 && ((w / h) - 9.0 / 16.0).abs() < 0.02
}

struct Pen<'a> {
    painter: &'a Painter,
    xf: &'a ViewXform,
    dashed: bool,
}

impl Pen<'_> {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.xf.to_screen(x, y)
    }

    fn line(&self, pts: Vec<Pos2>, stroke: Stroke) {
        if pts.len() < 2 {
            return;
        }
        if self.dashed {
            self.painter.extend(Shape::dashed_line(&pts, stroke, 5.0, 4.0));
        } else {
            self.painter.add(Shape::line(pts, stroke));
        }
    }

    fn rect(&self, r: DRect, stroke: Stroke) {
        let pts = vec![self.at(r[0], r[1]), self.at(r[2], r[1]), self.at(r[2], r[3]), self.at(r[0], r[3]), self.at(r[0], r[1])];
        self.line(pts, stroke);
    }

    /// A filled document rectangle (a turned view turns it with the image).
    fn fill(&self, r: DRect, c: Color32) {
        if r[2] <= r[0] || r[3] <= r[1] {
            return;
        }
        let pts = vec![self.at(r[0], r[1]), self.at(r[2], r[1]), self.at(r[2], r[3]), self.at(r[0], r[3])];
        self.painter.add(Shape::convex_polygon(pts, c, Stroke::NONE));
    }

    /// Unit-square polylines mapped onto `r`.
    fn guides(&self, r: DRect, guides: &[Polyline], stroke: Stroke) {
        for g in guides {
            let pts = g.iter().map(|[u, v]| self.at(r[0] + u * (r[2] - r[0]), r[1] + v * (r[3] - r[1]))).collect();
            self.line(pts, stroke);
        }
    }

    /// `r` minus `inner` (which lies inside it), filled.
    fn ring(&self, r: DRect, inner: DRect, c: Color32) {
        self.fill([r[0], r[1], r[2], inner[1]], c);
        self.fill([r[0], inner[3], r[2], r[3]], c);
        self.fill([r[0], inner[1], inner[0], inner[3]], c);
        self.fill([inner[2], inner[1], r[2], inner[3]], c);
    }
}

/// The overlays of `doc` on board `board` (document pixels), drawn over the image.
pub fn draw_board(painter: &Painter, xf: &ViewXform, doc: &Document, board: DRect) {
    let ctx = painter.ctx();
    let o = &doc.hr_overlays;
    let pen = Pen { painter, xf, dashed: o.dashed };
    let thin = |rgb: [u8; 3]| Stroke::new(1.0, color(rgb, o.opacity));
    let target = o.frame.map_or(board, |ratio| frame_in(board, ratio));
    if o.frame.is_some() {
        pen.ring(board, target, Color32::BLACK.gamma_multiply(o.dim));
    }
    if o.grid == GridMode::Divided {
        let st = thin(o.composition_color);
        let (cols, rows) = (f32::from(o.columns.max(1)), f32::from(o.rows.max(1)));
        let mut lines: Vec<Polyline> = (1..o.columns).map(|i| vec![[i as f32 / cols, 0.0], [i as f32 / cols, 1.0]]).collect();
        lines.extend((1..o.rows).map(|j| vec![[0.0, j as f32 / rows], [1.0, j as f32 / rows]]));
        pen.guides(target, &lines, st);
    }
    if let Some(img) = &o.image {
        image(ctx, painter, xf, target, img);
    }
    social(&pen, o, target);
    let [action, title] = o.safe_percents();
    for (on, pct) in [(o.action_safe, action), (o.title_safe, title)] {
        if on {
            pen.rect(inset(target, pct), thin(o.safe_color));
        }
    }
    let (sw, sh) = ((target[2] - target[0]) * xf.zoom_x(), (target[3] - target[1]) * xf.zoom);
    for p in &o.composition {
        if let Some(kind) = CropOverlay::from_id(&p.id) {
            pen.guides(target, &crate::crop_overlay::guides(kind, p.orient, sw, sh), thin(o.composition_color));
        }
    }
    if o.frame.is_some() {
        pen.rect(target, Stroke::new(1.5, color(o.frame_color, o.opacity)));
    }
}

/// The social platform's covered margins, lightly filled, with the safe area outlined. Only on a
/// 9:16 frame, where the platforms' layouts apply.
fn social(pen: &Pen<'_>, o: &Overlays, r: DRect) {
    if o.social.is_none() || !is_vertical_video(r) {
        return;
    }
    let [top, right, bottom, left] = o.social_margins.map(|m| m / 100.0);
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    let safe = [r[0] + left * w, r[1] + top * h, r[2] - right * w, r[3] - bottom * h];
    if safe[2] <= safe[0] || safe[3] <= safe[1] {
        return;
    }
    pen.ring(r, safe, color(o.safe_color, 0.18 * o.opacity));
    pen.rect(safe, Stroke::new(1.0, color(o.safe_color, o.opacity)));
}

/// The template image stretched over `r`, decoded once per image (cached by its bytes).
fn image(ctx: &egui::Context, painter: &Painter, xf: &ViewXform, r: DRect, img: &photocraft_doc::hr_overlays::OverlayImage) {
    let key = egui::Id::unique(("hr-overlay-image", std::sync::Arc::as_ptr(&img.bytes) as usize, img.bytes.len()));
    let tex = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(key));
    let tex = match tex {
        Some(t) => t,
        None => {
            let t = photocraft_codecs::decode(&img.bytes).ok().filter(|i| i.width() <= 8192 && i.height() <= 8192).map(|i| {
                let size = [i.width() as usize, i.height() as usize];
                let c = egui::ColorImage::from_rgba_unmultiplied(size, &i.to_rgba8());
                ctx.load_texture("hr-overlay-image", c, egui::TextureOptions::LINEAR)
            });
            ctx.data_mut(|d| d.insert_temp(key, t.clone()));
            t
        }
    };
    let Some(tex) = tex else { return };
    let mut mesh = egui::Mesh::with_texture(tex.id());
    let tint = Color32::WHITE.gamma_multiply(img.opacity);
    for (x, y, u, v) in [(r[0], r[1], 0.0, 0.0), (r[2], r[1], 1.0, 0.0), (r[2], r[3], 1.0, 1.0), (r[0], r[3], 0.0, 1.0)] {
        mesh.vertices.push(egui::epaint::Vertex { pos: xf.to_screen(x, y), uv: pos2(u, v), color: tint });
    }
    mesh.indices.extend([0, 1, 2, 0, 2, 3]);
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_fits_inside_its_board_at_its_ratio() {
        let f = frame_in([0.0, 0.0, 1920.0, 1080.0], [9.0, 16.0]);
        assert!(f[0] >= 0.0 && f[2] <= 1920.0 && f[1] >= 0.0 && f[3] <= 1080.0);
        assert!((((f[2] - f[0]) / (f[3] - f[1])) - 9.0 / 16.0).abs() < 1e-3);
        assert!(is_vertical_video(f));
    }

    #[test]
    fn safe_zones_nest_inside_the_frame() {
        let r = [0.0, 0.0, 100.0, 50.0];
        let (a, t) = (inset(r, 90.0), inset(r, 80.0));
        assert!(t[0] > a[0] && a[0] > r[0] && t[3] < a[3] && a[3] < r[3]);
    }
}
