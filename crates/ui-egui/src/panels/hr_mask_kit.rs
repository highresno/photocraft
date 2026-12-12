//! fork(masks): one behaviour for every mask in the Layers panel (UPSTREAM.md › One mask behaviour
//! everywhere). A layer mask, a vector mask, an effect's own mask and the overall Effects mask
//! share this file: the same thumbnail drawing, the same right-click menu (items a kind can't do
//! are greyed, never left out), the same clicks (click targets, ⇧ disables, ⌥ views, ⌘ loads
//! the selection, middle-click deletes or clears) and the same drag and drop (drag moves the mask
//! to another mask place, ⌥ copies, engine `layer.mask.transfer`).
//!
//! Deliberate differences, all from what a kind is: a vector mask is a path, so it has no
//! grayscale view, no Select and Mask, no filters and goes only to a vector-mask place; an
//! effect's mask and the Effects mask always exist (white = no masking), so they Clear instead of
//! Delete.

use egui::{Color32, Painter, Rect, Stroke, StrokeKind, pos2};
use photocraft_doc::{Layer, LayerContent, LayerId};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::mask_thumbs_ui::MaskKind;
use crate::theme::Tokens;

/// Which mask of a layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskRef {
    Layer,
    Vector,
    /// One effect's own mask: the stage id and the effect's row index.
    Effect {
        stage: u64,
        index: usize,
    },
    /// The overall mask of the layer's Effects list.
    Effects,
}

impl From<MaskKind> for MaskRef {
    fn from(k: MaskKind) -> Self {
        match k {
            MaskKind::Pixel => MaskRef::Layer,
            MaskKind::Vector => MaskRef::Vector,
        }
    }
}

type Act = (String, Value);

/// A mask being dragged: its layer and which mask.
pub type MaskDrag = (u64, MaskRef);

pub fn drag_key() -> egui::Id {
    egui::Id::unique("mask-drag")
}

impl MaskRef {
    /// English name ("Layer Mask"...), the key for `tl!`.
    pub fn noun(self) -> &'static str {
        match self {
            MaskRef::Layer => "Layer Mask",
            MaskRef::Vector => "Vector Mask",
            MaskRef::Effect { .. } => "Effect Mask",
            MaskRef::Effects => "Effects Mask",
        }
    }
    pub fn is_pixel(self) -> bool {
        self != MaskRef::Vector
    }
    /// The engine's `mask` / `stage` params for this mask.
    pub(crate) fn params(self, layer: u64) -> Value {
        match self {
            MaskRef::Layer => json!({"layer": layer, "mask": "layer"}),
            MaskRef::Vector => json!({"layer": layer, "mask": "vector"}),
            MaskRef::Effect { stage, .. } => json!({"layer": layer, "mask": "effect", "stage": stage}),
            MaskRef::Effects => json!({"layer": layer, "mask": "effects"}),
        }
    }
    /// Masks that always exist (white = nothing hidden) are cleared, never deleted.
    pub fn always_there(self) -> bool {
        matches!(self, MaskRef::Effect { .. } | MaskRef::Effects)
    }
}

/// Whether the mask is there, and whether it is on. The Effects mask counts as there (all white)
/// even before it was painted.
pub fn state(l: &Layer, r: MaskRef) -> Option<bool> {
    match r {
        MaskRef::Layer => l.mask.as_ref().map(|m| m.enabled),
        MaskRef::Vector => l.vector_mask.as_ref().map(|m| m.enabled),
        MaskRef::Effect { stage, .. } => l.effects.stage_masks.iter().find(|(s, _)| *s == stage).map(|(_, m)| m.enabled),
        MaskRef::Effects => l.filter_stack().map(|sm| sm.filter_mask.as_ref().is_none_or(|m| m.enabled)),
    }
}

fn painted(l: &Layer, r: MaskRef) -> bool {
    match r {
        MaskRef::Effects => l.filter_stack().is_some_and(|sm| sm.filter_mask.is_some()),
        _ => state(l, r).is_some(),
    }
}

/// Clicking the mask: target it, so painting and Properties go to it.
pub fn target(l: &Layer, r: MaskRef) -> Vec<Act> {
    let id = l.id.0;
    match r {
        MaskRef::Layer => vec![("layer.select".into(), json!({"layer": id})), ("ui.maskTarget".into(), json!(true))],
        MaskRef::Vector => vec![("layer.select".into(), json!({"layer": id})), ("ui.vectorMaskTarget".into(), json!(true))],
        MaskRef::Effect { stage, index } => vec![("ui.hrStageMask".into(), json!({"layer": id, "index": index, "stage": stage}))],
        MaskRef::Effects => vec![("layer.select".into(), json!({"layer": id})), ("ui.filterMaskTarget".into(), json!(id))],
    }
}

/// Paint on the active layer's layer mask (`on`) or on its content: the one switch the Layers
/// panel and the Animation timeline both use.
pub(crate) fn set_layer_mask_target(app: &mut PhotocraftApp, on: bool) {
    app.end_filter_mask_view();
    app.ui.mask_target = on;
    app.ui.vector_mask_target = false;
    app.ui.filter_mask_target = None;
    if app.ui.mask_target {
        app.target_mask_over_colour_rows();
    }
    app.sync_mask_targets();
}

/// ⇧-click / Disable: turn the mask off or on.
pub fn toggle(l: &Layer, r: MaskRef) -> Option<Act> {
    let id = l.id.0;
    let on = state(l, r)?;
    Some(match r {
        MaskRef::Layer => ("layer.layerMask.enabled".into(), json!({"layer": id, "enabled": !on})),
        MaskRef::Vector => ("layer.vectorMask.enabled".into(), json!({"layer": id, "enabled": !on})),
        MaskRef::Effect { stage, .. } => ("layer.liveEffects.stageMask".into(), json!({"layer": id, "stage": stage, "action": "toggle"})),
        // Nothing painted yet: nothing to turn off.
        MaskRef::Effects if !painted(l, r) => return None,
        MaskRef::Effects => ("layer.smartFilter.disableFilterMask".into(), json!({"layer": id, "enabled": !on})),
    })
}

/// ⌥-click: the mask alone in grayscale (⇧⌥: as a red overlay). A vector mask is a path: none.
pub fn view(l: &Layer, r: MaskRef, overlay: bool) -> Option<Vec<Act>> {
    let mode = if overlay { "toggleOverlay" } else { "toggleGray" };
    let id = l.id.0;
    let view = |mask: &str| (photocraft_engine::mask_view_cmds::ID.to_string(), json!({"layer": id, "mode": mode, "mask": mask}));
    match r {
        MaskRef::Layer => Some(vec![view("layer")]),
        MaskRef::Vector => None,
        MaskRef::Effect { .. } => Some(target(l, r).into_iter().chain([view("filter")]).collect()),
        MaskRef::Effects if painted(l, r) => Some(target(l, r).into_iter().chain([view("filter")]).collect()),
        MaskRef::Effects => None,
    }
}

/// ⌘-click and the menu's selection items: load the mask into the selection.
pub fn load(l: &Layer, r: MaskRef, operation: &str) -> Option<Act> {
    let id = l.id.0;
    match r {
        MaskRef::Layer => Some(("select.loadSelection".into(), json!({"channel": "mask", "layer": id, "operation": operation}))),
        MaskRef::Vector => Some(("select.loadSelection".into(), json!({"channel": "vectorMask", "layer": id, "operation": operation}))),
        MaskRef::Effects if !painted(l, r) => None,
        _ => {
            let mut p = r.params(id);
            p["operation"] = json!(operation);
            Some((photocraft_engine::cmd::hr_mask_transfer::SELECTION.into(), p))
        }
    }
}

/// Delete (layer and vector masks) or Clear (masks that are always there).
pub fn remove(l: &Layer, r: MaskRef) -> Option<Act> {
    let id = l.id.0;
    match r {
        MaskRef::Layer => Some(("layer.layerMask.delete".into(), json!({"layer": id}))),
        MaskRef::Vector => Some(("layer.vectorMask.delete".into(), json!({"layer": id}))),
        _ => clear(l, r),
    }
}

pub fn clear(l: &Layer, r: MaskRef) -> Option<Act> {
    let id = l.id.0;
    match r {
        MaskRef::Layer => Some(("layer.layerMask.clear".into(), json!({"layer": id}))),
        MaskRef::Vector => None,
        MaskRef::Effect { stage, .. } => Some(("layer.liveEffects.stageMask".into(), json!({"layer": id, "stage": stage, "action": "clear"}))),
        MaskRef::Effects => painted(l, r).then(|| ("layer.smartFilter.deleteFilterMask".into(), json!({"layer": id}))),
    }
}

pub fn invert(l: &Layer, r: MaskRef) -> Vec<Act> {
    let id = l.id.0;
    match r {
        MaskRef::Layer => vec![
            ("layer.select".into(), json!({"layer": id})),
            ("ui.maskTarget".into(), json!(true)),
            ("image.adjustments.invert".into(), json!({"target": "mask"})),
        ],
        MaskRef::Vector => vec![("layer.select".into(), json!({"layer": id})), ("layer.vectorMask.edit".into(), json!({"layer": id, "invert": true}))],
        MaskRef::Effect { stage, .. } => vec![("layer.liveEffects.stageMask".into(), json!({"layer": id, "stage": stage, "action": "invert"}))],
        MaskRef::Effects => target(l, r).into_iter().chain([("image.adjustments.invert".to_string(), json!({"target": "filterMask"}))]).collect(),
    }
}

/// Every modifier-click on a mask thumbnail, the same for each kind: ⌘ loads the selection
/// (⇧ add, ⌥ subtract, ⇧⌥ intersect), ⌥ views, ⇧ disables. `None`: a plain click (target it).
pub fn modifier_click(l: &Layer, r: MaskRef, m: egui::Modifiers) -> Option<Vec<Act>> {
    if m.command {
        return load(l, r, crate::channels_panel::load_operation(m)).map(|a| vec![a]);
    }
    if m.alt {
        // A vector mask has no view: ⌥ does nothing rather than a plain click.
        return Some(view(l, r, m.shift).unwrap_or_default());
    }
    if m.shift {
        return Some(toggle(l, r).into_iter().collect());
    }
    None
}

/// Draw a mask thumbnail the same way everywhere: the mask (white when there is none yet), the
/// red X when it is off, the target outline when painting goes to it.
pub fn paint_thumb(painter: &Painter, t: &Tokens, r: Rect, tex: Option<egui::TextureId>, enabled: bool, targeted: bool) {
    match tex {
        Some(tex) => _ = painter.image(tex, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE),
        None => _ = painter.rect_filled(r, 0.0, Color32::WHITE),
    }
    if !enabled {
        let st = Stroke::new(1.5, t.danger);
        let k = r.shrink(1.0);
        painter.line_segment([k.left_top(), k.right_bottom()], st);
        painter.line_segment([k.right_top(), k.left_bottom()], st);
    }
    if targeted {
        crate::mask_thumbs_ui::paint_brackets(painter, r, t.text);
    }
}

/// Apply: a layer mask goes into the pixels, a vector mask becomes pixels. A mask on an effect
/// or the Effects list has none: the effects stay live (Magnus, 2026-12-09). The label, and the
/// steps when `ok` says the command can run.
pub fn apply(r: MaskRef, ok: &dyn Fn(&str) -> bool) -> (String, Option<Vec<Act>>) {
    match r {
        MaskRef::Layer => (tl!("Apply Layer Mask").to_string(), ok("layer.layerMask.apply").then(|| vec![("layer.layerMask.apply".to_string(), Value::Null)])),
        MaskRef::Vector => {
            (tl!("Rasterize Vector Mask").to_string(), ok("layer.rasterize.vectorMask").then(|| vec![("layer.rasterize.vectorMask".to_string(), Value::Null)]))
        }
        _ => (format!("{} {}", tl!("Apply"), tl!(r.noun())), None),
    }
}

/// The mask right-click menu, one for every kind. Items a kind can't do are greyed.
pub fn menu(app: &PhotocraftApp, ui: &mut egui::Ui, l: &Layer, r: MaskRef, actions: &mut Vec<Act>) {
    let Some(on) = state(l, r) else { return };
    let noun = r.noun();
    let id = l.id.0;
    let has_selection = app.session.active().is_some_and(|s| s.doc.selection.is_some());
    let is_active = app.session.active().is_some_and(|s| s.active_layer == Some(l.id));
    // Menu-bar enablement for commands that run on the active layer.
    let menu_ok = |cmd: &str| !is_active || crate::menus::is_enabled(app, cmd);
    crate::widgets::menu_scroll(ui, |ui| {
        ui.set_min_width(220.0);
        let select = (!matches!(r, MaskRef::Effect { .. })).then(|| ("layer.select".to_string(), json!({"layer": id})));
        let item = |ui: &mut egui::Ui, actions: &mut Vec<Act>, label: String, acts: Option<Vec<Act>>| {
            let shown = acts.as_ref().is_some_and(|a| !a.is_empty());
            if ui.add_enabled(shown, egui::Button::new(label)).clicked()
                && let Some(a) = acts
            {
                // Act on this mask's layer, like the row menu.
                actions.extend(select.clone());
                actions.extend(a);
                ui.close();
            }
        };
        let fmt = |verb: &str| format!("{} {}", tl!(verb), tl!(noun));
        item(ui, actions, fmt(if on { "Disable" } else { "Enable" }), toggle(l, r).map(|a| vec![a]));
        let delete = (!r.always_there()).then(|| remove(l, r)).flatten();
        item(ui, actions, fmt("Delete"), delete.map(|a| vec![a]));
        item(ui, actions, fmt("Clear"), clear(l, r).map(|a| vec![a]));
        let apply = apply(r, &menu_ok);
        item(ui, actions, apply.0, apply.1);
        item(ui, actions, fmt("Invert"), Some(invert(l, r)));
        ui.separator();
        for (label, op) in [("Add Mask to Selection", "add"), ("Subtract Mask from Selection", "subtract"), ("Intersect Mask with Selection", "intersect")] {
            item(ui, actions, tl!(label).to_string(), load(l, r, op).map(|a| vec![a]));
        }
        let from_sel = (has_selection && r.is_pixel()).then(|| {
            let mut p = r.params(id);
            p["action"] = json!("fromSelection");
            vec![(photocraft_engine::cmd::hr_mask_transfer::SELECTION.to_string(), p)]
        });
        item(ui, actions, tl!("Mask from Selection").to_string(), from_sel);
        ui.separator();
        let refine = match r {
            MaskRef::Layer | MaskRef::Effect { .. } => Some(target(l, r).into_iter().chain([("select.selectAndMask".to_string(), Value::Null)]).collect()),
            _ => None,
        };
        item(ui, actions, tl!("Select and Mask…").to_string(), refine);
        if r.is_pixel() {
            if let Some(filter) = mask_filter_menu(ui) {
                actions.extend(target(l, r));
                actions.push(("ui.hrMaskFilter".into(), json!({"command": filter})));
            }
        } else {
            ui.add_enabled(false, egui::Button::new(tl!("Apply Filter to Mask")));
        }
        ui.separator();
        item(ui, actions, tl!("Mask Properties…").to_string(), Some(target(l, r).into_iter().chain([("ui.properties".to_string(), json!(true))]).collect()));
        // The overlay's colour and opacity are one setting for every mask: the Layer Mask
        // Display Options dialog, or Properties, where every mask shows them.
        let options = match r {
            MaskRef::Layer => vec![("ui.maskTarget".to_string(), json!(true)), ("channel.options".to_string(), Value::Null)],
            _ => target(l, r).into_iter().chain([("ui.properties".to_string(), json!(true))]).collect(),
        };
        let options = Some(options);
        item(ui, actions, tl!("Mask Options…").to_string(), options);
    });
}

/// Filters offered by "Apply Filter to Mask", which filter the mask itself. Any other way of
/// adding a filter adds a new effect.
const MASK_FILTERS: &[(&str, &str)] = &[
    ("filter.blur.gaussianBlur", "Gaussian Blur…"),
    ("filter.blur.motionBlur", "Motion Blur…"),
    ("filter.noise.median", "Median…"),
    ("filter.noise.addNoise", "Add Noise…"),
    ("filter.other.minimum", "Minimum…"),
    ("filter.other.maximum", "Maximum…"),
];

fn mask_filter_menu(ui: &mut egui::Ui) -> Option<&'static str> {
    let mut picked = None;
    ui.menu_button(tl!("Apply Filter to Mask"), |ui| {
        for &(id, label) in MASK_FILTERS {
            if ui.button(tl!(label)).clicked() {
                picked = Some(id);
                ui.close();
            }
        }
    });
    picked
}

// ---------------------------------------------------------------------------------------------
// Drag and drop

/// Start dragging mask `r` of `layer`.
pub fn start_drag(ctx: &egui::Context, layer: LayerId, r: MaskRef) {
    ctx.data_mut(|d| d.insert_temp::<MaskDrag>(drag_key(), (layer.0, r)));
}

pub fn dragged(ctx: &egui::Context) -> Option<MaskDrag> {
    ctx.data(|d| d.get_temp::<MaskDrag>(drag_key()))
}

/// The command for dropping mask `src` of `from` on mask place `dst` of `to`.
pub fn transfer(from: u64, src: MaskRef, to: u64, dst: MaskRef, copy: bool, replace: bool) -> Act {
    let mut p = src.params(from);
    let d = dst.params(to);
    p["to"] = json!(to);
    p["toMask"] = d["mask"].clone();
    if let Some(stage) = d.get("stage") {
        p["toStage"] = stage.clone();
    }
    p["copy"] = json!(copy);
    p["replace"] = json!(replace);
    (photocraft_engine::cmd::hr_mask_transfer::ID.into(), p)
}

/// Dropping a dragged mask on the trash: a layer or vector mask asks as Photoshop does; a mask
/// that is always there is cleared.
pub fn trash_action(doc: &photocraft_doc::Document, (layer, r): MaskDrag) -> Option<Act> {
    match r {
        MaskRef::Layer => Some(crate::mask_trash_prompt::drop_action(layer, MaskKind::Pixel)),
        MaskRef::Vector => Some(crate::mask_trash_prompt::drop_action(layer, MaskKind::Vector)),
        _ => clear(doc.layer(LayerId(layer))?, r),
    }
}

/// Whether mask place `dst` of `l` can take the dragged `src` of layer `from`, and whether it
/// would replace a mask there.
fn accepts(l: &Layer, (from, src): MaskDrag, dst: MaskRef) -> Option<bool> {
    if src.is_pixel() != dst.is_pixel() || (from == l.id.0 && src == dst) {
        return None;
    }
    if dst == MaskRef::Vector && matches!(l.content, LayerContent::Shape(_)) {
        return None;
    }
    if dst == MaskRef::Effects && l.filter_stack().is_none() {
        return None;
    }
    Some(painted(l, dst) || matches!(dst, MaskRef::Effect { .. }))
}

/// Drop a dragged mask on mask place `dst` of `l`, shown at `target`: outlined while the pointer
/// is over `area`, dropped on release (⌥ copies). `explicit`: the pointer is on that mask itself,
/// so it may replace one there; else only an empty place takes it.
pub fn drop_on(ctx: &egui::Context, ui: &egui::Ui, l: &Layer, (dst, explicit): (MaskRef, bool), (area, outline): (Rect, Rect), actions: &mut Vec<Act>) -> bool {
    let Some(drag) = dragged(ctx) else { return false };
    let Some(p) = ctx.input(|i| i.pointer.interact_pos()) else { return false };
    if !area.intersect(ui.clip_rect()).contains(p) {
        return false;
    }
    let Some(taken) = accepts(l, drag, dst) else { return false };
    if taken && !explicit {
        return false;
    }
    let t = Tokens::get(ctx);
    ui.painter().rect_stroke(outline.shrink(1.0), t.radius_sm, Stroke::new(2.0, t.accent), StrokeKind::Inside);
    if ctx.input(|i| i.pointer.any_released()) {
        actions.push(transfer(drag.0, drag.1, l.id.0, dst, ctx.input(|i| i.modifiers.alt), taken));
    }
    true
}

/// A dragged mask's name under the pointer, and the copy cursor while ⌥ is held.
pub fn drag_feedback(ctx: &egui::Context) {
    let Some((_, r)) = dragged(ctx) else { return };
    if let Some(p) = ctx.input(|i| i.pointer.interact_pos()) {
        crate::layer_transfer::ghost(ctx, p, tl!(r.noun()));
    }
    if ctx.input(|i| i.modifiers.alt) {
        ctx.set_cursor_icon(egui::CursorIcon::Copy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::{LayerMask, Path, Subpath, VectorMask};

    fn layer() -> Layer {
        let mut l = Layer::new("a", LayerContent::Raster(photocraft_raster::Surface::new(photocraft_color::PixelFormat::RGBA8)));
        l.mask = Some(LayerMask::reveal_all());
        l.vector_mask = Some(VectorMask::new(Path { subpaths: vec![Subpath::polygon(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)])], ..Default::default() }));
        l
    }

    #[test]
    fn every_kind_answers_the_same_clicks() {
        let l = layer();
        for r in [MaskRef::Layer, MaskRef::Vector] {
            assert!(toggle(&l, r).is_some(), "{r:?} ⇧-click");
            assert!(modifier_click(&l, r, egui::Modifiers::COMMAND).is_some_and(|a| !a.is_empty()), "{r:?} ⌘-click");
            assert!(remove(&l, r).is_some(), "{r:?} middle-click");
            assert!(modifier_click(&l, r, egui::Modifiers::NONE).is_none(), "plain click targets");
        }
        assert!(view(&l, MaskRef::Vector, false).is_none(), "a path has no grayscale view");
        assert!(modifier_click(&l, MaskRef::Vector, egui::Modifiers::ALT).is_some_and(|a| a.is_empty()), "⌥ on a vector mask does nothing");
    }

    #[test]
    fn drops_keep_kinds_apart() {
        let l = layer();
        let mut other = layer();
        other.id = LayerId(l.id.0 + 1);
        other.mask = None;
        assert_eq!(accepts(&other, (l.id.0, MaskRef::Vector), MaskRef::Vector), Some(true), "taken: needs the mask itself");
        assert_eq!(accepts(&other, (l.id.0, MaskRef::Layer), MaskRef::Layer), Some(false), "free");
        assert_eq!(accepts(&other, (l.id.0, MaskRef::Vector), MaskRef::Layer), None, "no mixing");
        assert_eq!(accepts(&l, (l.id.0, MaskRef::Layer), MaskRef::Layer), None, "onto itself");
        assert_eq!(accepts(&other, (l.id.0, MaskRef::Layer), MaskRef::Effects), None, "no Effects list");
        let (id, p) = transfer(1, MaskRef::Effect { stage: 7, index: 0 }, 2, MaskRef::Layer, true, false);
        assert_eq!(id, photocraft_engine::cmd::hr_mask_transfer::ID);
        assert_eq!((p["mask"].as_str(), p["stage"].as_u64(), p["toMask"].as_str(), p["copy"].as_bool()), (Some("effect"), Some(7), Some("layer"), Some(true)));
    }
}
