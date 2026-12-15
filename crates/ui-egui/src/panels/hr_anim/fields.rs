//! fork(animation): value fields of animatable properties (UPSTREAM.md › Animation mode), coloured like
//! Blender's, with K / Alt+K and the keyframe menu. The fields themselves live in the panels;
//! these tags tell them how to look.

use egui::{Color32, Rect, Ui};
use photocraft_doc::LayerId;
use photocraft_doc::hr_anim::{HrFieldState, HrProp};
use serde_json::{Value, json};

use super::active;
use crate::PhotocraftApp;
// Blender's state colours for animated values: shared tokens (`hr_tokens::anim`).
use crate::hr_tokens::anim::{ANIM, ANIM_INK, KEY, KEY_INK, PEND, PEND_INK};

/// What a value field shows for an animatable property.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldTag {
    pub(super) layer: LayerId,
    pub(super) prop: HrProp,
    state: HrFieldState,
    keys: bool,
}

impl FieldTag {
    pub(crate) fn fill(&self) -> Option<Color32> {
        match self.state {
            HrFieldState::Static => None,
            HrFieldState::OnKey => Some(KEY),
            HrFieldState::Animated => Some(ANIM),
            HrFieldState::Changed => Some(PEND),
        }
    }

    pub(crate) fn ink(&self) -> Option<Color32> {
        match self.state {
            HrFieldState::Static => None,
            HrFieldState::OnKey => Some(KEY_INK),
            HrFieldState::Animated => Some(ANIM_INK),
            HrFieldState::Changed => Some(PEND_INK),
        }
    }
}

/// The tag for `prop` of `layer`: coloured whenever it is animated, keyable in Animation mode.
pub(crate) fn field_tag(app: &PhotocraftApp, layer: LayerId, prop: HrProp) -> Option<FieldTag> {
    let doc = &app.session.active()?.doc;
    doc.timeline.as_ref()?;
    let state = photocraft_doc::hr_anim::field_state(doc, layer, prop);
    let keys = active(app);
    (keys || state != HrFieldState::Static).then_some(FieldTag { layer, prop, state, keys })
}

fn next_tag_id() -> egui::Id {
    egui::Id::unique("hr-anim-next-field")
}
fn hovered_field_id() -> egui::Id {
    egui::Id::unique("hr-anim-hovered-field")
}
pub(super) fn queue_id() -> egui::Id {
    egui::Id::unique("hr-anim-queue")
}

/// The next value field drawn this frame shows `tag`.
pub(crate) fn tag_next(ui: &Ui, tag: Option<FieldTag>) {
    let n = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| match tag {
        Some(t) => {
            d.insert_temp(next_tag_id(), (n, t));
        }
        None => {
            d.remove::<(u64, FieldTag)>(next_tag_id());
        }
    });
}

fn fx_tags_id() -> egui::Id {
    egui::Id::unique("hr-anim-fx-tags")
}

/// fork(pixel-effects, animation): tags for an effect's values (UPSTREAM.md › Lens Flare), for an editor that only knows
/// its fields: [`fx_tag`] hands them out by slot this frame.
pub(crate) fn set_fx_tags(app: &PhotocraftApp, ctx: &egui::Context, layer: LayerId, stage: u64, slots: &[u16]) {
    let n = ctx.cumulative_pass_nr();
    let tags: Vec<(u16, FieldTag)> = slots.iter().filter_map(|&slot| field_tag(app, layer, HrProp::Fx { stage, slot }).map(|t| (slot, t))).collect();
    ctx.data_mut(|d| d.insert_temp(fx_tags_id(), (n, tags)));
}

/// fork(animation): the tag [`set_fx_tags`] gave `slot` this frame.
pub(crate) fn fx_tag(ctx: &egui::Context, slot: u16) -> Option<FieldTag> {
    let n = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Vec<(u16, FieldTag)>)>(fx_tags_id()))
        .filter(|(at, _)| *at == n)
        .and_then(|(_, v)| v.into_iter().find(|(s, _)| *s == slot).map(|(_, t)| t))
}

fn fx_paths_id() -> egui::Id {
    egui::Id::unique("hr-anim-fx-paths")
}

/// fork(animation, live-effects): tags for every number and colour in an effect's `params`
/// (UPSTREAM.md › Keyframes for every Effect): a form then asks [`fx_key_tag`] by its field key.
pub(crate) fn set_fx_param_tags(app: &PhotocraftApp, ctx: &egui::Context, layer: LayerId, stage: u64, params: &serde_json::Value) {
    use photocraft_doc::hr_anim_params as ap;
    let paths = ap::paths(params);
    let slots: Vec<u16> = paths.iter().map(|p| ap::slot_of(p)).collect();
    set_fx_tags(app, ctx, layer, stage, &slots);
    let n = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(fx_paths_id(), (n, paths)));
}

/// fork(animation): the tag for the form field `key` of the effect [`set_fx_param_tags`] set up
/// this frame: its own top-level value, else the one deeper in that ends in `key` (a Layer
/// Style's `distance` is `/fx/DropShadow/distance`, its `opacity` `/fx/…/common/opacity`).
pub(crate) fn fx_key_tag(ctx: &egui::Context, key: &str) -> Option<FieldTag> {
    let n = ctx.cumulative_pass_nr();
    let (at, paths) = ctx.data(|d| d.get_temp::<(u64, Vec<String>)>(fx_paths_id()))?;
    if at != n {
        return None;
    }
    // Inner Shadow's Choke and Inner Glow's Choke are stored as spread.
    let key = if key == "choke" { "spread" } else { key };
    let top = format!("/{key}");
    let end = format!("/{key}");
    let path = paths.iter().find(|p| **p == top).or_else(|| paths.iter().find(|p| p.ends_with(&end)))?;
    fx_tag(ctx, photocraft_doc::hr_anim_params::slot_of(path))
}

/// Called by the value field: the tag meant for it, if any.
pub(crate) fn take_field_tag(ui: &Ui) -> Option<FieldTag> {
    let n = ui.ctx().cumulative_pass_nr();
    ui.data_mut(|d| take(d, next_tag_id())).filter(|(at, _)| *at == n).map(|(_, t)| t)
}

fn take(d: &mut egui::util::IdTypeMap, id: egui::Id) -> Option<(u64, FieldTag)> {
    let v = d.get_temp::<(u64, FieldTag)>(id);
    d.remove::<(u64, FieldTag)>(id);
    v
}

/// Called by the value field once drawn: note it under the pointer (for K) and give it the
/// keyframe menu.
pub(crate) fn field_drawn(ui: &Ui, resp: &egui::Response, rect: Rect, tag: FieldTag) {
    if !tag.keys {
        return;
    }
    if ui.rect_contains_pointer(rect) {
        let n = ui.ctx().cumulative_pass_nr();
        ui.data_mut(|d| d.insert_temp(hovered_field_id(), (n, tag)));
    }
    let on_key = tag.state == HrFieldState::OnKey;
    let animated = tag.state != HrFieldState::Static;
    let target = json!({"layer": tag.layer.0, "prop": tag.prop.id()});
    resp.context_menu(|ui| {
        if menu_row(ui, if on_key { "Replace Keyframe" } else { "Add Keyframe" }, "K") {
            queue(ui.ctx(), "anim.setKey", target.clone());
        }
        if ui.add_enabled(on_key, egui::Button::new(tl!("Delete Keyframe")).shortcut_text("Alt+K")).clicked() {
            queue(ui.ctx(), "anim.deleteKey", target.clone());
            ui.close();
        }
        if ui.add_enabled(animated, egui::Button::new(tl!("Clear Animation"))).clicked() {
            queue(ui.ctx(), "anim.clear", target.clone());
            ui.close();
        }
    });
}

fn menu_row(ui: &mut Ui, label: &str, keys: &str) -> bool {
    let clicked = ui.add(egui::Button::new(crate::i18n::t(label)).shortcut_text(keys)).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

fn queue(ctx: &egui::Context, id: &str, params: Value) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<(String, Value)>>(queue_id()).push((id.to_string(), params)));
}

/// The keyable field under the pointer last frame.
pub(super) fn hovered_field(ctx: &egui::Context) -> Option<FieldTag> {
    let n = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, FieldTag)>(hovered_field_id())).filter(|(at, _)| at + 1 >= n).map(|(_, t)| t)
}
