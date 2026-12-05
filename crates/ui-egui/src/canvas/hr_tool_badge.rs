//! fork: every tool shows its own toolbar icon as a small badge beside the pointer, so the active
//! tool can be told apart on the canvas (UPSTREAM.md › Tool icon cursors). The pointer keeps its
//! hotspot (system arrow or crosshair); the badge sits below-right of it, white with a dark
//! outline so it reads on any image, rasterized at the screen's pixel density.

use egui::{Color32, CursorIcon, Pos2, Rect, Vec2, vec2};

use crate::state::Tool;

/// Icon side in points.
const SIZE: f32 = 14.0;

/// Whether `icon` is a plain pointer that says nothing about the tool, so the badge is needed.
/// Brush outlines, the pens' nibs, the pipette, the hand, the I-beam and resize arrows are left
/// alone: they already show what the tool does.
pub(crate) fn plain(icon: CursorIcon) -> bool {
    matches!(icon, CursorIcon::Default | CursorIcon::Crosshair | CursorIcon::Move | CursorIcon::Copy | CursorIcon::PointingHand)
}

/// Draw `tool`'s icon beside the pointer at `p` when the cursor set for it is [`plain`].
/// `extra` forces it for tools that draw their own neutral pointer (Red Eye's ring).
pub(crate) fn draw(ctx: &egui::Context, tool: Tool, p: Pos2, icon: CursorIcon, extra: bool) {
    if !(extra || plain(icon)) {
        return;
    }
    let name = crate::icons::tool_icon(tool);
    if !crate::icons::exists(name) {
        return;
    }
    // A crosshair is short, so the badge can sit closer than beside the taller arrow.
    let offset = if matches!(icon, CursorIcon::Default | CursorIcon::Copy | CursorIcon::PointingHand) { vec2(19.0, 21.0) } else { vec2(15.0, 15.0) };
    let ppp = ctx.pixels_per_point().max(0.5);
    // Whole physical pixels, so the glyph's strokes stay sharp.
    let snap = |v: f32| (v * ppp).round() / ppp;
    let c = p + offset;
    let rect = Rect::from_center_size(Pos2::new(snap(c.x), snap(c.y)), Vec2::splat(SIZE));
    let area = egui::Area::new(egui::Id::unique("hr-tool-badge")).order(egui::Order::Tooltip).fixed_pos(rect.min).constrain(false).interactable(false);
    area.show(ctx, |ui| {
        let halo = crate::icons::image(name, SIZE, Color32::from_black_alpha(210));
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)] {
            halo.paint_at(ui, rect.translate(vec2(dx, dy)));
        }
        crate::icons::image(name, SIZE, Color32::WHITE).paint_at(ui, rect);
    });
}
