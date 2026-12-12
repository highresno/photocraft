//! fork(animation): the Animation timeline's names column (UPSTREAM.md › Animation mode): each layer's
//! name with its fold caret, Draw per Frame film strip, mask thumbnail and lock; each property's
//! name, coloured value and ‹ ◆ › buttons; and what a click there does.

use egui::{Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use photocraft_doc::hr_anim::HrFieldState;
use serde_json::{Value, json};

use super::AnimUi;
use super::rows::{MASK_LINE, Row};
use super::timeline::Snap;
use super::tracks::{ROW_H, row_open};
use crate::hr_tokens::anim::{self, ANIM_TEXT, KEY, PEND};
use crate::theme::{self, Tokens};

/// What a names cell needs besides its row.
pub(super) struct Cell<'a> {
    pub(super) snap: &'a Snap,
    /// The cell, and the part of it inside the rows area.
    pub(super) lc: Rect,
    pub(super) rows_rect: Rect,
    /// Painting goes to the active layer's mask, and the rows' mask thumbnails.
    pub(super) mask_target: bool,
    pub(super) mask_tex: &'a std::collections::HashMap<u64, egui::TextureId>,
}

/// Left indent of a row's caret and name.
pub(super) fn indent(row: &Row) -> f32 {
    8.0 + row.depth.min(8) as f32 * 12.0
}

/// Draws the names cell of line `j` of `row` (`None`: the layer itself). `None` when the line's
/// property is gone (the line then gets nothing more).
pub(super) fn cell(ui: &mut Ui, a: &AnimUi, row: &Row, j: Option<usize>, c: &Cell<'_>, acts: &mut Vec<(String, Value)>) -> Option<()> {
    let t = Tokens::get(ui.ctx());
    let (lc, rows_rect) = (c.lc, c.rows_rect);
    let names = ui.painter().with_clip_rect(c.lc.intersect(rows_rect));
    names.rect_filled(lc, 0.0, t.dock);
    let selected = c.snap.active == Some(row.id) && j.is_none();
    if selected {
        names.rect_filled(Rect::from_min_size(lc.min, vec2(2.0, ROW_H)), 0.0, t.accent);
    }
    names.hline(lc.x_range(), lc.bottom() - 0.5, Stroke::new(1.0, anim::row_line()));
    let dim = |c: Color32| if row.locked { c.gamma_multiply(0.45) } else { c };
    match j {
        None => layer_cell(ui, a, row, selected, &names, c, acts),
        Some(MASK_LINE) => {
            let x0 = lc.left() + indent(row) + 22.0;
            names.text(pos2(x0, lc.center().y), Align2::LEFT_CENTER, tl!("Layer Mask"), theme::medium(12.0), dim(t.text_dim));
        }
        Some(j) => {
            let tr = row.tracks.get(j)?;
            let x0 = lc.left() + indent(row) + 22.0;
            names.text(pos2(x0, lc.center().y), Align2::LEFT_CENTER, crate::i18n::t(&tr.prop.label()), theme::medium(12.0), dim(t.text_dim));
            // Value, coloured by its state, then ‹ ◆ ›.
            let vcol = match tr.state {
                HrFieldState::OnKey => KEY,
                HrFieldState::Animated => ANIM_TEXT,
                HrFieldState::Changed => PEND,
                HrFieldState::Static => t.text,
            };
            let bx = lc.right() - 60.0;
            names.text(pos2(bx - 6.0, lc.center().y), Align2::RIGHT_CENTER, tr.prop.format(tr.value), theme::mono(11.0), dim(vcol));
            key_buttons(ui, row, tr, bx, &names, c, acts);
        }
    }
    Some(())
}

/// A layer's cell: right-click menu, fold caret, name, film strip, mask thumbnail and lock.
fn layer_cell(ui: &mut Ui, a: &AnimUi, row: &Row, selected: bool, names: &egui::Painter, c: &Cell<'_>, acts: &mut Vec<(String, Value)>) {
    let t = Tokens::get(ui.ctx());
    let (lc, rows_rect) = (c.lc, c.rows_rect);
    let indent = indent(row);
    // Right-click a layer: key its position, scale, rotation or opacity at the playhead.
    let mresp = ui.interact(lc.intersect(rows_rect), egui::Id::unique(("hr-anim-row-menu", row.id.0)), Sense::click());
    mresp.context_menu(|ui| layer_menu(ui, row, acts));
    if row.has_under() {
        let open = row_open(a, row);
        let c = pos2(lc.left() + indent + 6.0, lc.center().y);
        let pts = if open {
            vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
        } else {
            vec![c + vec2(-2.0, -4.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 4.0)]
        };
        names.add(Shape::convex_polygon(pts, t.text_faint, Stroke::NONE));
    }
    let ink = if row.locked {
        t.text_faint
    } else if selected {
        t.accent_text
    } else {
        t.text
    };
    let strip = row.pixel || row.cells.is_some();
    let name_right = lc.right() - super::rows::buttons_w(row);
    let g = names.layout(row.name.clone(), theme::medium(12.0), ink, f32::INFINITY);
    let gy = lc.center().y - g.size().y / 2.0;
    names.with_clip_rect(Rect::from_min_max(lc.min, pos2(name_right, lc.bottom())).intersect(rows_rect)).galley(
        pos2(lc.left() + indent + 16.0, gy),
        g,
        ink,
    );
    // Draw per Frame: the film strip switches the layer between one picture and a
    // drawing per frame.
    if strip {
        let on = row.cells.is_some();
        let sr = Rect::from_center_size(pos2(lc.right() - 16.0, lc.center().y), vec2(22.0, 20.0));
        let sresp = ui.interact(sr.intersect(rows_rect), egui::Id::unique(("hr-anim-per-frame", row.id.0)), Sense::click());
        let tip = if on {
            tl!("Draw per Frame is on: click for one picture on every frame")
        } else {
            tl!("Draw per Frame: a drawing per frame on this layer")
        };
        let sresp = sresp.on_hover_text(tip);
        sresp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, tl!("Draw per Frame")));
        if sresp.hovered() {
            names.rect_filled(sr, t.radius_sm, t.hover);
        }
        paint_strip(
            names,
            sr.center(),
            on,
            if on {
                t.accent
            } else if sresp.hovered() {
                t.text
            } else {
                t.text_faint
            },
        );
        if sresp.clicked() && !row.locked {
            acts.push(("anim.drawPerFrame".into(), json!({"layer": row.id.0, "on": !on})));
        }
    }
    // fork(animation): the mask's thumbnail and its Mask per Frame button (UPSTREAM.md › Animation mode).
    let targeted = selected && c.mask_target;
    super::rows::mask_controls(ui, (row, lc, lc.intersect(rows_rect)), (c.mask_tex.get(&row.id.0).copied(), targeted), acts);
    if row.locked {
        let lx = super::rows::lock_x(row, lc);
        let lr = Rect::from_center_size(pos2(lx, lc.center().y), vec2(20.0, 20.0));
        let lresp = ui.interact(lr.intersect(rows_rect), egui::Id::unique(("hr-anim-unlock", row.id.0)), Sense::click());
        let lresp = lresp.on_hover_text(tl!("Locked in Layers: click to unlock"));
        if lresp.hovered() {
            names.rect_filled(lr, t.radius_sm, t.hover);
        }
        crate::icons::paint(ui, lr, "lock", 13.0, t.accent);
        if lresp.clicked() {
            acts.push(("layer.setProps".into(), json!({"layer": row.id.0, "locks": {"all": false}})));
        }
    }
}

/// A layer's right-click menu: Add Keyframe for its properties, Mask per Frame, Draw per Frame.
fn layer_menu(ui: &mut Ui, row: &Row, acts: &mut Vec<(String, Value)>) {
    let t = Tokens::get(ui.ctx());
    let l = row.id.0;
    ui.add_enabled_ui(!row.locked, |ui| {
        ui.label(egui::RichText::new(tl!("Add Keyframe")).color(t.text_faint));
        let pose = row.movable || row.tracks.iter().any(|tr| tr.prop.is_pose());
        let mut items: Vec<(&str, Vec<&str>)> = Vec::new();
        if pose {
            items.push(("Position", vec!["x", "y"]));
            items.push(("Scale", vec!["scale"]));
            items.push(("Rotation", vec!["rotation"]));
        }
        items.push(("Opacity", vec!["opacity"]));
        for (label, props) in items {
            if ui.button(crate::i18n::t(label)).clicked() {
                for prop in props {
                    acts.push(("anim.setKey".into(), json!({"layer": l, "prop": prop})));
                }
                ui.close();
            }
        }
        if let Some(m) = row.mask.as_ref().filter(|m| !m.per_drawing) {
            ui.separator();
            let on = m.cells.is_some();
            let label = if on { tl!("Stop Mask per Frame") } else { tl!("Mask per Frame") };
            if ui.button(label).clicked() {
                acts.push(("anim.maskPerFrame".into(), json!({"layer": l, "on": !on})));
                ui.close();
            }
        }
        if row.pixel || row.cells.is_some() {
            ui.separator();
            let on = row.cells.is_some();
            let label = if on { tl!("Stop Drawing per Frame") } else { tl!("Draw per Frame") };
            if ui.button(label).clicked() {
                acts.push(("anim.drawPerFrame".into(), json!({"layer": l, "on": !on})));
                ui.close();
            }
        }
    });
}

/// A property's ‹ ◆ › buttons: previous key, add or delete the key at the playhead, next key.
fn key_buttons(ui: &mut Ui, row: &Row, tr: &super::rows::TrackSnap, bx: f32, names: &egui::Painter, c: &Cell<'_>, acts: &mut Vec<(String, Value)>) {
    let t = Tokens::get(ui.ctx());
    let (lc, rows_rect) = (c.lc, c.rows_rect);
    let frame = c.snap.current as u32;
    let on_key = tr.keys.iter().any(|k| k.frame == frame);
    let prev = tr.keys.iter().rev().find(|k| k.frame < frame).map(|k| k.frame);
    let next = tr.keys.iter().find(|k| k.frame > frame).map(|k| k.frame);
    let target = json!({"layer": row.id.0, "prop": tr.prop.id()});
    for (b, (glyph, tip)) in [("‹", "Previous key"), (if on_key { "◆" } else { "◇" }, if on_key { "Delete keyframe" } else { "Add keyframe" }), ("›", "Next key")]
        .into_iter()
        .enumerate()
    {
        let br = Rect::from_min_size(pos2(bx + b as f32 * 18.0, lc.center().y - 9.0), vec2(16.0, 18.0));
        let bresp = ui.interact(br.intersect(rows_rect), egui::Id::unique(("hr-anim-kn", row.id.0, tr.prop.id(), b)), Sense::click());
        let bresp = bresp.on_hover_text(crate::i18n::t(tip));
        if bresp.hovered() {
            names.rect_filled(br, 3.0, t.hover);
        }
        let ink = if b == 1 && on_key {
            KEY
        } else if bresp.hovered() {
            t.text
        } else {
            t.text_faint
        };
        if b == 1 {
            let c = br.center();
            let pts = vec![c + vec2(0.0, -4.5), c + vec2(4.5, 0.0), c + vec2(0.0, 4.5), c + vec2(-4.5, 0.0)];
            if on_key {
                names.add(Shape::convex_polygon(pts, ink, Stroke::NONE));
            } else {
                names.add(Shape::closed_line(pts, Stroke::new(1.5, ink)));
            }
        } else {
            names.text(br.center(), Align2::CENTER_CENTER, glyph, theme::medium(13.0), ink);
        }
        if bresp.clicked() {
            match b {
                0 => {
                    if let Some(f) = prev {
                        acts.push(("timeline.setFrame".into(), json!({ "frame": f })));
                    }
                }
                1 => acts.push((if on_key { "anim.deleteKey" } else { "anim.setKey" }.into(), target.clone())),
                _ => {
                    if let Some(f) = next {
                        acts.push(("timeline.setFrame".into(), json!({ "frame": f })));
                    }
                }
            }
        }
    }
}

/// Clicks in the names column: the caret folds, the name selects the layer.
pub(super) fn clicks(ctx: &egui::Context, a: &mut AnimUi, snap: &Snap, rows_rect: Rect, row_clicks: &[(usize, Option<usize>, Rect)], mask_target: bool, acts: &mut Vec<(String, Value)>) {
    if let Some(p) = ctx.input(|i| i.pointer.primary_pressed().then(|| i.pointer.interact_pos()).flatten())
        && rows_rect.contains(p)
        && let Some((i, None, lc)) = row_clicks.iter().find(|(_, _, r)| r.contains(p))
        && let Some(row) = snap.rows.get(*i)
        && !super::rows::on_controls(row, *lc, p)
    {
        if row.has_under() && p.x < lc.left() + indent(row) + 14.0 {
            match row.folder {
                // A group folds like in Layers (Alt: every group).
                Some(open) => {
                    let all = ctx.input(|i| i.modifiers.alt);
                    acts.push(("layer.setExpanded".into(), json!({"layer": row.id.0, "expanded": !open, "all": all})));
                }
                None => {
                    if !a.closed.remove(&row.id.0) {
                        a.closed.insert(row.id.0);
                    }
                }
            }
        } else if snap.active != Some(row.id) || mask_target {
            acts.push(("layer.select".into(), json!({"layer": row.id.0})));
            if mask_target {
                acts.push(("ui.maskTarget".into(), json!(false)));
            }
        }
    }
}

/// A small film strip: a frame with sprocket holes; filled when Draw per Frame is on.
fn paint_strip(p: &egui::Painter, c: Pos2, on: bool, ink: Color32) {
    let r = Rect::from_center_size(c, vec2(14.0, 11.0));
    if on {
        p.rect_filled(r, 2.0, ink);
    } else {
        p.rect_stroke(r, 2.0, Stroke::new(1.25, ink), egui::StrokeKind::Inside);
    }
    let hole = if on { anim::STRIP_HOLE } else { ink };
    for i in 0..3 {
        let x = r.left() + 3.5 + i as f32 * 3.5;
        for y in [r.top() + 2.0, r.bottom() - 2.0] {
            p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(1.6, 1.4)), 0.0, hole);
        }
    }
}
