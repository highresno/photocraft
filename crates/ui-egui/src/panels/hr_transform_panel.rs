//! fork(transform): Window › Transform (UPSTREAM.md › Transform panel), Blender-style: the active
//! layer's own Position, Rotation, Scale, Size and Pivot, plus Reset Transform and a linked
//! shape's Follow Position. The numbers are the layer's transform (engine
//! `cmd::hr_placement`), not the box around its pixels, so painting leaves them alone. Edits run
//! `layer.hrPlace`; in Animation mode each field keys with K like Opacity does.
//!
//! Position counts from the top-left of the artboard the layer is on, in the rulers' unit. Pivot
//! is the pivot's offset from the layer's centre, in its original pixels.

use photocraft_doc::hr_anim::HrProp;
use photocraft_doc::{Layer, LayerId};
use photocraft_engine::cmd::hr_placement::{self, PLACE_ID, Placement};
use serde_json::{Value, json};

use crate::layer_props_ui::{LINK_W, LenUnit};
use crate::props_layout::{LABEL_GAP, LABEL_W, stacked_label};
use crate::theme::{ROW_GAP, Tokens};
use crate::{PhotocraftApp, widgets};

pub(crate) fn panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let Some(st) = app.session.active() else {
        empty(ui, tl!("No document"));
        return;
    };
    let doc = st.doc.clone();
    let Some(layer) = st.active_layer.and_then(|id| doc.layer(id)) else {
        empty(ui, tl!("No layer selected"));
        return;
    };
    ui.push_id(("hr-transform-panel", doc.id, layer.id.0), |ui| {
        crate::props_layout::header(ui, layer);
        ui.add_space(6.0);
        if let Some(board) = layer.artboard() {
            if let Some(p) = board_rows(app, ui, layer.id, board.rect)
                && let Err(e) = app.run("layer.artboard.set", p)
            {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            return;
        }
        let Some(now) = hr_placement::read(&doc, layer) else {
            let why = if hr_placement::movable(layer) { tl!("Empty layer") } else { tl!("Fills the canvas") };
            crate::panels::hr_vector_panels::hint(ui, why);
            return;
        };
        let mut run: Vec<(String, Value)> = Vec::new();
        rows(app, ui, layer, &now, &mut run);
        crate::panels::hr_linked_ui::rows(app, ui, layer, &mut run); // fork(vector-tools): UPSTREAM.md › Linked Duplicate
        for (id, p) in run {
            if let Err(e) = app.run(&id, p) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
    });
}

fn empty(ui: &mut egui::Ui, text: &str) {
    ui.add_space(8.0);
    crate::panels::hr_vector_panels::hint(ui, text);
}

fn caption(ui: &mut egui::Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(2.0);
    ui.label(egui::RichText::new(text).size(11.5).color(t.text_dim));
}

fn place(layer: LayerId, key: &str, v: f64) -> (String, Value) {
    (PLACE_ID.into(), json!({"layer": layer.0, key: v}))
}

/// An artboard's Position and Size, as Properties shows them (UPSTREAM.md › Fixes from the full app test).
fn board_rows(app: &PhotocraftApp, ui: &mut egui::Ui, id: LayerId, r: photocraft_geom::Rect) -> Option<Value> {
    let u = LenUnit::of(app);
    let w = ((ui.available_width() - 2.0 * (LABEL_W + LABEL_GAP) - LINK_W - 2.0 * LABEL_GAP) / 2.0).max(36.0);
    let (bw, bh) = (f64::from(r.width()), f64::from(r.height()));
    let mut out = None;
    let mut field = |ui: &mut egui::Ui, key: &str, label: &str, name: &str, now: f64, extent: f64| {
        if let Some(v) = len_field(ui, (key, id.0), label, name, now, w, u, extent.max(1.0), None) {
            out = Some(json!({"layer": id.0, key: v.round()}));
        }
    };
    caption(ui, tl!("Position"));
    pair(ui, |ui| {
        field(ui, "x", "X", tl!("Position X"), f64::from(r.x0), bw);
        ui.add_space(LINK_W + LABEL_GAP);
        field(ui, "y", "Y", tl!("Position Y"), f64::from(r.y0), bh);
    });
    caption(ui, tl!("Size"));
    pair(ui, |ui| {
        field(ui, "width", "W", tl!("Width"), bw, bw);
        ui.add_space(LINK_W + LABEL_GAP);
        field(ui, "height", "H", tl!("Height"), bh, bh);
    });
    out
}

fn rows(app: &PhotocraftApp, ui: &mut egui::Ui, layer: &Layer, now: &Placement, run: &mut Vec<(String, Value)>) {
    let id = layer.id;
    let u = LenUnit::of(app);
    let board = app.session.active().map_or(photocraft_geom::Rect::EMPTY, |s| photocraft_engine::artboard_cmds::hr_canvas::layer_rect(&s.doc, id));
    let (zx, zy) = (f64::from(board.x0), f64::from(board.y0));
    let (dw, dh) = (f64::from(board.width()).max(1.0), f64::from(board.height()).max(1.0));
    let w = ((ui.available_width() - 2.0 * (LABEL_W + LABEL_GAP) - LINK_W - 2.0 * LABEL_GAP) / 2.0).max(36.0);

    caption(ui, tl!("Position"));
    pair(ui, |ui| {
        let tag = crate::panels::hr_anim::field_tag(app, id, HrProp::X);
        if let Some(v) = len_field(ui, ("x", id.0), "X", tl!("Position X"), now.pos[0] - zx, w, u, dw, tag) {
            run.push(place(id, "x", v + zx));
        }
        ui.add_space(LINK_W + LABEL_GAP);
        let tag = crate::panels::hr_anim::field_tag(app, id, HrProp::Y);
        if let Some(v) = len_field(ui, ("y", id.0), "Y", tl!("Position Y"), now.pos[1] - zy, w, u, dh, tag) {
            run.push(place(id, "y", v + zy));
        }
    });

    caption(ui, tl!("Rotation"));
    pair(ui, |ui| {
        let tag = crate::panels::hr_anim::field_tag(app, id, HrProp::Rotation);
        if let Some(v) = num_field(ui, ("r", id.0), "A", tl!("Rotation"), now.rotation, -360.0..=360.0, "°", w, tag) {
            run.push(place(id, "rotation", v));
        }
    });

    caption(ui, tl!("Scale"));
    let link_key = egui::Id::unique(("hr-transform-link", id.0));
    let linked = ui.data(|d| d.get_temp::<bool>(link_key)).unwrap_or(true);
    let (sx, sy) = (now.scale[0] * 100.0, now.scale[1].abs() * 100.0);
    pair(ui, |ui| {
        let tag = crate::panels::hr_anim::field_tag(app, id, HrProp::Scale);
        if let Some(v) = num_field(ui, ("sx", id.0), "X", tl!("Scale X"), sx, 0.1..=100_000.0, "%", w, tag) {
            let y = if linked && sx.abs() > 1e-6 { sy * v / sx } else { sy };
            run.push((PLACE_ID.into(), json!({"layer": id.0, "scaleX": v, "scaleY": y})));
        }
        if crate::icons::button(ui, if linked { "link" } else { "unlink" }, LINK_W, linked, tl!("Link width and height")).clicked() {
            ui.data_mut(|d| d.insert_temp(link_key, !linked));
        }
        let tag = crate::panels::hr_anim::field_tag(app, id, HrProp::Scale);
        if let Some(v) = num_field(ui, ("sy", id.0), "Y", tl!("Scale Y"), sy, 0.1..=100_000.0, "%", w, tag) {
            let x = if linked && sy.abs() > 1e-6 { sx * v / sy } else { sx };
            run.push((PLACE_ID.into(), json!({"layer": id.0, "scaleX": x, "scaleY": v})));
        }
    });

    caption(ui, tl!("Size"));
    let [bw, bh] = now.base;
    let [cw, ch] = now.size();
    pair(ui, |ui| {
        if let Some(v) = len_field(ui, ("w", id.0), "W", tl!("Width"), cw, w, u, cw.max(1.0), None)
            && bw > 0.0
        {
            let x = v / bw * 100.0;
            let y = if linked && cw > 0.0 { sy * v / cw } else { sy };
            run.push((PLACE_ID.into(), json!({"layer": id.0, "scaleX": x, "scaleY": y})));
        }
        ui.add_space(LINK_W + LABEL_GAP);
        if let Some(v) = len_field(ui, ("h", id.0), "H", tl!("Height"), ch, w, u, ch.max(1.0), None)
            && bh > 0.0
        {
            let y = v / bh * 100.0;
            let x = if linked && ch > 0.0 { sx * v / ch } else { sx };
            run.push((PLACE_ID.into(), json!({"layer": id.0, "scaleX": x, "scaleY": y})));
        }
    });

    caption(ui, tl!("Pivot"));
    pair(ui, |ui| {
        if let Some(v) = num_field(ui, ("px", id.0), "X", tl!("Pivot X"), now.pivot[0], -1e6..=1e6, "px", w, None) {
            run.push(place(id, "pivotX", v));
        }
        ui.add_space(LINK_W + LABEL_GAP);
        if let Some(v) = num_field(ui, ("py", id.0), "Y", tl!("Pivot Y"), now.pivot[1], -1e6..=1e6, "px", w, None) {
            run.push(place(id, "pivotY", v));
        }
    });
    ui.add_space(ROW_GAP);
    ui.horizontal(|ui| {
        ui.add_space(LABEL_W + LABEL_GAP);
        let centred = now.pivot.iter().all(|v| v.abs() < 1e-3);
        let r = ui.add_enabled_ui(!centred, |ui| widgets::secondary_button(ui, tl!("Center Pivot"), w)).inner;
        if r.on_hover_text(tl!("Put the pivot back in the middle of the layer; the layer stays where it is")).clicked() {
            run.push((PLACE_ID.into(), json!({"layer": id.0, "centerPivot": true})));
        }
    });

    ui.add_space(ROW_GAP * 2.0);
    widgets::hairline(ui);
    ui.add_space(ROW_GAP);
    crate::panels::hr_vector_panels::hint(ui, &format!("{} {} × {} px", tl!("Original:"), bw.round(), bh.round()));
    ui.add_space(ROW_GAP);
    let resettable = app.session.is_enabled("layer.smartObjects.resetTransform");
    let r = ui.add_enabled_ui(resettable, |ui| widgets::secondary_button(ui, tl!("Reset Transform"), 2.0 * w + LABEL_W)).inner;
    if r.on_hover_text(tl!("Back to the original's size and angle, where it is now")).clicked() {
        run.push(("layer.smartObjects.resetTransform".into(), json!({"layer": id.0})));
    }
    ui.add_space(ROW_GAP);
}

fn pair(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = LABEL_GAP;
        add(ui);
    });
    ui.add_space(ROW_GAP);
}

/// A number field that reports its value once committed (drag released, Enter, focus lost) and
/// changed by more than its rounding. `tag` colours and keys it in Animation mode.
#[expect(clippy::too_many_arguments)]
fn num_field(
    ui: &mut egui::Ui,
    id: (&str, u64),
    label: &str,
    name: &str,
    current: f64,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    width: f32,
    tag: Option<crate::panels::hr_anim::FieldTag>,
) -> Option<f64> {
    stacked_label(ui, tl!(label), &[tl!("X"), tl!("Y"), tl!("W"), tl!("H"), tl!("A")], LABEL_W, 2.0);
    let key = ui.make_persistent_id(("hr-transform-field", id));
    let mut v = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or(current as f32);
    crate::panels::hr_anim::tag_next(ui, tag);
    let resp = widgets::value_field(ui, &mut v, range, suffix, width).accessible_name(name);
    commit(ui, key, resp, v).filter(|v| (v - current).abs() >= 0.01)
}

/// A length field in the rulers' unit; `extent` is what 100 % means. Reports document px.
#[expect(clippy::too_many_arguments)]
fn len_field(
    ui: &mut egui::Ui,
    id: (&str, u64),
    label: &str,
    name: &str,
    current: f64,
    width: f32,
    u: LenUnit,
    extent: f64,
    tag: Option<crate::panels::hr_anim::FieldTag>,
) -> Option<f64> {
    stacked_label(ui, tl!(label), &[tl!("X"), tl!("Y"), tl!("W"), tl!("H"), tl!("A")], LABEL_W, 2.0);
    let key = ui.make_persistent_id(("hr-transform-field", id));
    let mut v = ui.data(|d| d.get_temp::<f32>(key)).unwrap_or_else(|| u.shown(current, extent));
    let units = widgets::FieldUnits { unit: u.unit, dpi: u.dpi, ppi: u.ppi };
    crate::panels::hr_anim::tag_next(ui, tag);
    let resp = widgets::value_field_len(ui, &mut v, -300_000.0..=300_000.0, u.unit.suffix(), width, units, extent).accessible_name(name);
    let px = commit(ui, key, resp, v)?;
    let px = u.px(px as f32, extent);
    ((px - current).abs() >= 0.01).then_some(px)
}

/// Hold the typed value while the field is dragged or focused; give it once committed.
fn commit(ui: &mut egui::Ui, key: egui::Id, resp: egui::Response, v: f32) -> Option<f64> {
    if resp.dragged() || resp.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, v));
        return None;
    }
    ui.data_mut(|d| d.remove::<f32>(key));
    (resp.drag_stopped() || resp.lost_focus() || resp.changed()).then_some(f64::from(v))
}

#[cfg(test)]
mod tests {
    use crate::PhotocraftApp;
    use egui_kittest::kittest::{NodeT, Queryable};
    use serde_json::json;

    /// An artboard shows its position and size, and typing a width resizes it.
    #[test]
    fn an_artboard_has_its_position_and_size_here() {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), Default::default());
        app.run("file.new", json!({"width": 300, "height": 200})).unwrap();
        let id = app.run("layer.new.artboard", json!({"rect": [340, 10, 120, 80]})).unwrap()["layer"].clone();
        app.run("layer.select", json!({ "layer": id })).unwrap();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(320.0, 300.0)).build_ui_state(
            |ui, app| {
                // The first pass has no fonts yet.
                if ui.ctx().fonts(|f| f.families().contains(&egui::FontFamily::Name("medium".into()))) {
                    super::panel(app, ui);
                }
            },
            app,
        );
        PhotocraftApp::setup_context(&h.ctx, Default::default());
        h.run_steps(3);
        let shown = |h: &egui_kittest::Harness<'_, PhotocraftApp>, name: &str| h.get_by_label(name).accesskit_node().value().unwrap_or_default();
        assert!(shown(&h, "Width").starts_with("120"), "{}", shown(&h, "Width"));
        assert!(shown(&h, "Height").starts_with("80"));
        h.state_mut().run("layer.artboard.set", json!({"layer": id, "width": 150})).unwrap();
        h.run_steps(3);
        assert!(shown(&h, "Width").starts_with("150"));
    }
}
