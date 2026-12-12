//! fork(artboards): a selected layer dragged wholly off its board (UPSTREAM.md › The active artboard is the
//! canvas). It stays on that board, which hides it; while it is selected it shows faintly where it
//! lies, with a box, and a Move press there picks it (engine `hr_canvas::off_board_at`), so it can
//! be dragged back.

use egui::{Color32, Pos2, Stroke, pos2};
use photocraft_engine::artboard_cmds::hr_canvas;

use super::ViewXform;
use crate::PhotocraftApp;

/// How strongly art past its board shows (here, and while transforming in `transform_tool/draw.rs`).
pub(crate) const GHOST_ALPHA: f32 = 0.35;
/// The longest side of the faint picture, in texels.
const GHOST_SIDE: i32 = 512;

/// The cached faint picture of one layer: (layer, document revision) and its texture.
#[derive(Clone)]
struct Ghost(u64, u64, egui::TextureHandle);

/// Draws every selected layer of the active document that lies wholly off its board.
pub(crate) fn draw(app: &PhotocraftApp, painter: &egui::Painter, xf: &ViewXform) {
    let Some(st) = app.session.active() else { return };
    let doc = &st.doc;
    if !doc.has_artboards() {
        return;
    }
    let accent = crate::theme::Tokens::get(painter.ctx()).accent;
    let to_scr = |x: i32, y: i32| xf.to_screen(x as f32, y as f32);
    for id in st.selected_layers() {
        let Some(b) = hr_canvas::off_board(doc, id) else { continue };
        let Some(layer) = doc.layer(id) else { continue };
        let corners = [to_scr(b.x0, b.y0), to_scr(b.x1, b.y0), to_scr(b.x1, b.y1), to_scr(b.x0, b.y1)];
        if let Some(tex) = ghost(painter.ctx(), st.revision, layer, b) {
            let mut mesh = egui::Mesh::with_texture(tex);
            let tint = Color32::WHITE.gamma_multiply(GHOST_ALPHA);
            for (p, uv) in corners.iter().zip([pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)]) {
                mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv, color: tint });
            }
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            painter.add(mesh);
        }
        let mut ring: Vec<Pos2> = corners.to_vec();
        ring.push(corners[0]);
        painter.add(egui::Shape::dashed_line(&ring, Stroke::new(1.0, accent), 4.0, 3.0));
    }
}

/// The faint picture of `layer` over document rect `b`, cached per document revision. `None` for
/// a layer with no pixels of its own (a group: only its box shows).
fn ghost(ctx: &egui::Context, revision: u64, layer: &photocraft_doc::Layer, b: photocraft_geom::Rect) -> Option<egui::TextureId> {
    let s = layer.surface()?;
    let key = egui::Id::unique(("hr-off-board-ghost", layer.id.0));
    if let Some(g) = ctx.data(|d| d.get_temp::<Ghost>(key))
        && g.0 == layer.id.0
        && g.1 == revision
    {
        return Some(g.2.id());
    }
    let (w, h) = (b.width().max(1) as i32, b.height().max(1) as i32);
    let step = (w.max(h) / GHOST_SIDE + 1).max(1);
    let (tw, th) = ((w / step).max(1) as usize, (h / step).max(1) as usize);
    let n = s.channels();
    let mut px = [0.0f32; 8];
    let mut out = vec![Color32::TRANSPARENT; tw * th];
    for (i, c) in out.iter_mut().enumerate() {
        let (tx, ty) = ((i % tw) as i32, (i / tw) as i32);
        s.read_pixel(b.x0.saturating_add(tx * step), b.y0.saturating_add(ty * step), &mut px[..n]);
        let v = photocraft_raster::to_rgba(&s.format(), &px[..n]);
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        *c = Color32::from_rgba_unmultiplied(q(v[0]), q(v[1]), q(v[2]), q(v[3]));
    }
    let img = egui::ColorImage::new([tw, th], out);
    let tex = ctx.load_texture("hr-off-board-ghost", img, egui::TextureOptions::LINEAR);
    let id = tex.id();
    ctx.data_mut(|d| d.insert_temp(key, Ghost(layer.id.0, revision, tex)));
    Some(id)
}
