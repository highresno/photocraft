//! fork(search-names): every feature in the command search (Ctrl+Space) (UPSTREAM.md › Every feature in Search).
//!
//! Search lists the menus and the tools. Commands this fork adds without a menu place (vector
//! effects, Generative Fill, Shy Layer, …) come from the engine's one list,
//! `photocraft_engine::cmd::hr_registry::ids`, so a new command is found automatically. Only the
//! steps a tool, panel or drag runs with its own params are left out, in [`INTERNAL`], each with
//! the reason. Rows that can't run now are greyed with a [`hint`] saying why.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::panels::hr_anim::{self, Mode};
use crate::panels::hr_vector_fx_list;

mod no_menu; // the original's commands without a menu place

/// Fork commands Search leaves out, and why. Everything else in `hr_registry` is listed.
pub(crate) const INTERNAL: &[(&str, &str)] = &[
    ("vector.effects", "the Effects list's own edits (reorder, settings)"),
    ("layer.liveEffects.stackStyle", "dragging in the Effects list"),
    ("layer.liveEffects.duplicate", "the Effects list's row menu"),
    ("layer.liveEffects.transfer", "dragging effects between layers"),
    ("layer.liveEffects.stageMask", "the Effects list's mask button"),
    ("layer.liveEffects.setStyle", "Properties while editing an effect"),
    ("layer.liveEffects.setBlurType", "Blur's Type dropdown"),
    // fork(live-effects): Looks (UPSTREAM.md › Looks); New Look and Looks Library are in Search.
    ("layer.liveEffects.groupLook", "Ctrl+G or the row menu on the selected effects in Layers"),
    ("layer.liveEffects.ungroupLook", "a Look's row menu and its Properties"),
    ("layer.liveEffects.leaveLook", "an effect's row menu inside a Look"),
    ("layer.liveEffects.insertLook", "the Looks library and the Effects menu's Looks tab"),
    ("layer.liveEffects.renameLook", "a Look's Name in Properties"),
    ("layer.liveEffects.lookJson", "the Looks library's Save"),
    ("layer.liveEffects.duplicateLook", "Ctrl+D or the row menu on a Look"),
    ("layer.liveEffects.joinLook", "Add Effect on a Look's Properties"),
    ("filter.blur.hrProgressiveBlur", "a type of Blur (its Type dropdown)"),
    ("layer.hrSetTransform", "W, H and angle of the original (the Transform panel now uses layer.hrPlace)"),
    ("layer.hrPlace", "the Transform panel's fields"),
    ("layer.mask.transfer", "dragging a mask between layers"),
    ("layer.mask.selection", "the mask menus (Load Selection, Add Mask)"),
    ("vector.copyStyle", "the Style Picker tool"),
    ("path.hrCopy", "Edit › Copy with a path selected"),
    ("vector.fillAt", "the Paint Bucket on vector shapes"),
    ("vector.gradientFill", "the Gradient tool on vector shapes"),
    ("vector.pathfinder", "the Pathfinder panel's buttons"),
    ("vector.shapeBuilder", "the Shape Builder tool"),
    ("vector.shapeBuilderRegions", "the Shape Builder tool's preview"),
    ("vector.pencil", "the Vector Pencil tool"),
    ("vector.smoothAlong", "the Smooth tool"),
    ("vector.knife", "the Knife tool"),
    ("vector.erase", "the Vector Eraser tool"),
    ("vector.transformTool", "the Rotate, Reflect, Scale and Shear tools"),
    ("align.objects", "the Align panel's buttons (Layer › Align is searchable)"),
    ("align.distribute", "the Align panel's buttons"),
    ("align.distributeSpacing", "the Align panel's buttons"),
    ("path.cut", "the Scissors tool"),
    ("path.roundCorners", "the live corner widget on paths"),
    ("image.generativeVariant", "the variant arrows of a Generative layer"),
    ("image.generativeCloudKey", "the model picker's Add API key"),
    ("image.generativeMore", "started by itself after Generative Fill makes its first variant"),
    ("image.generativeSetup", "the model's Download button in the tool options"),
    ("anim.info", "a query for agents"),
    ("anim.drawing", "painting a layer drawn per frame"),
    // fork(animation): kept for automation; Draw per Frame replaced the separate layer type (2026-12-07).
    ("anim.newFrameLayer", "automation only; Draw per Frame (anim.drawPerFrame) is the feature"),
    ("anim.setCells", "dragging drawings in the timeline"),
    ("anim.pasteKeys", "Ctrl+C and Ctrl+V on keyframes in the timeline"),
    ("anim.copyCells", "the timeline's copy"),
    ("anim.deleteCells", "the timeline's delete"),
    ("anim.maskDrawing", "painting a mask drawn per frame"),
    // fork(guides-fields-text): Grid overlays (UPSTREAM.md › Grid overlays); each guide and safe zone is in Search.
    ("view.overlays.set", "the Grid popout's fields"),
    ("view.overlays.get", "a query for agents"),
    ("view.overlays.preset", "New Document presets that come with overlays"),
];

/// Opens the Color Picker for the foreground colour (a click on its swatch, by name).
const COLOR_PICKER: &str = "tools.hrColorPicker";

/// Where a fork command lives, shown as its search row's muted path, by id prefix (first match).
/// Every listed fork command needs one (a test checks), so a new command gets a place.
const PLACES: &[(&str, &[&str])] = &[
    ("vector.fx.", &["Effects", "Vector Effects"]),
    ("layer.effects.", &["Effects"]),
    ("layer.liveEffects.look", &["Effects", "Looks"]), // fork(live-effects): New Look (UPSTREAM.md › Looks)
    ("image.generative", &["Contextual Task Bar"]),
    ("layer.setShy", &["Layers"]),
    ("layer.lockOthers", &["Layers"]), // ⌥-click a row's padlock
    ("layer.hrLinkedDuplicate", &["Layers"]),
    ("layer.hrUnlinkShape", &["Layers"]),
    ("layer.hrLinkFollow", &["Transform"]),
    ("anim.", &["Animation"]),
    ("path.", &["Anchor Points"]),
    ("vector.", &["Vector"]),
    ("view.overlay", &["Properties", "Rulers & Grids", "Grid Overlays"]), // fork(guides-fields-text)
];

/// The place shown for fork command `id`.
pub(crate) fn place(id: &str) -> Option<&'static [&'static str]> {
    no_menu::place(id).or_else(|| PLACES.iter().find(|(prefix, _)| id.starts_with(prefix)).map(|(_, path)| *path))
}

fn internal(id: &str) -> bool {
    INTERNAL.iter().any(|(i, _)| *i == id)
}

/// A fork command Search lists that no menu has.
pub(crate) struct Extra {
    pub id: &'static str,
    /// The engine's English label (shown through `tr_id`, which applies Magnus's names).
    pub label: &'static str,
    pub path: &'static [&'static str],
}

/// Every fork command not in a menu (`in_menus`) and not [`INTERNAL`], in registration order, then
/// the original's own ([`no_menu::LISTED`]).
pub(crate) fn extras(in_menus: &HashSet<String>) -> Vec<Extra> {
    photocraft_engine::cmd::hr_registry::ids()
        .into_iter()
        .filter(|id| !in_menus.contains(*id) && !internal(id))
        .chain(no_menu::listed(in_menus))
        .filter_map(|id| {
            let c = photocraft_engine::commands::find(id)?;
            Some(Extra { id, label: c.label, path: place(id).unwrap_or(&[]) })
        })
        .collect()
}

/// fork(pixel-effects): a Blur type listed as its own Search row (UPSTREAM.md › One Blur effect).
pub(crate) struct TypeRow {
    /// `<Blur's id>#<type key>`, so favorites and Recent keep it apart from the Blur itself.
    pub id: String,
    pub key: &'static str,
    /// The type's name, the last step of the row's path ("Effects › Blur › Zoom").
    pub label: &'static str,
}

/// Search's rows for the types of command `id`: every Blur type for the one Blur, none otherwise.
pub(crate) fn type_rows(id: &str) -> Vec<TypeRow> {
    use photocraft_engine::cmd::hr_blur;
    if id != hr_blur::GAUSSIAN {
        return Vec::new();
    }
    hr_blur::TYPES.iter().map(|t| TypeRow { id: format!("{id}#{}", t.key), key: t.key, label: t.label }).collect()
}

/// The command and type key of a [`type_rows`] id.
pub(crate) fn split_type(id: &str) -> Option<(&str, &str)> {
    let (base, key) = id.split_once('#')?;
    type_rows(base).iter().any(|t| t.key == key).then_some((base, key))
}

/// Runs a [`type_rows`] pick: a new Blur already of that type, as if picked in its Type dropdown.
fn invoke_type(app: &mut PhotocraftApp, ctx: &egui::Context, base: &str, key: &str) -> Result<Value, String> {
    let empty = json!({});
    if let Some(r) = crate::panels::hr_fx_quick_add::intercept_as(app, ctx, base, &empty, Some(key)) {
        return r;
    }
    // Not a live effect here (a mask is targeted): its dialog, set to the type.
    let dialog = crate::filter_dialog::open(app, base).ok_or("no document is open")?;
    crate::panels::hr_blur_ui::preset_dialog(app, dialog, key);
    Ok(json!({"dialog": dialog}))
}

/// Why command `id` can't run now, for its greyed search row; `None` when nobody says.
pub(crate) fn hint(app: &PhotocraftApp, id: &str) -> Option<String> {
    if hr_vector_fx_list::contains(id) {
        return Some(tl!("Works on Vector layers").to_string());
    }
    let c = photocraft_engine::commands::find(id)?;
    let reason = (c.enabled)(&app.session).err()?;
    let mut chars = reason.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// Runs a search pick of a fork command whose engine command alone would need a panel's params:
/// the mode switch, a vector effect (added and shown in Properties, as from the Effects menu),
/// Generative Fill (its dialog) and Export Video (the Export video menu's last choices). `None`
/// leaves `id` to the usual dispatch.
pub(crate) fn invoke(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if let Some((base, key)) = split_type(id) {
        return Some(invoke_type(app, ctx, base, key));
    }
    if id == COLOR_PICKER {
        return Some(Ok(json!({"dialog": crate::color_picker_ui::open(app, "foreground")})));
    }
    if let Some(m) = Mode::from_command(id) {
        hr_anim::set_mode(app, m);
        return Some(Ok(json!({"mode": m.label()})));
    }
    if !params.as_object().is_none_or(serde_json::Map::is_empty) {
        return None;
    }
    if hr_vector_fx_list::contains(id) {
        crate::panels::hr_vector_fx_ui::add(app, ctx, None, id);
        return Some(Ok(Value::Null));
    }
    // fork(guides-fields-text): the frame, social zone and image need the Grid popout's choices.
    if crate::panels::hr_overlays_popout::opens_for(id) {
        crate::panels::hr_overlays_popout::request_open(ctx);
        return Some(Ok(json!({"popout": "Grid Overlays"})));
    }
    match id {
        "image.generativeFill" => Some(Ok(json!({"dialog": crate::dialogs::open_command_dialog(app, id, "Generative Fill…")}))),
        "anim.exportVideo" => Some(hr_anim::export_video(app)),
        _ => None,
    }
}

/// Whether the shell's mode command or Color Picker `id` can run (always), or `None` for other ids.
pub(crate) fn is_enabled(id: &str) -> Option<bool> {
    (id == COLOR_PICKER || Mode::from_command(id).is_some()).then_some(true)
}

/// The tick of mode command `id`: on while that mode is current.
pub(crate) fn checked(app: &PhotocraftApp, id: &str) -> Option<bool> {
    Mode::from_command(id).map(|m| hr_anim::mode(app) == m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_fork_command_has_a_place() {
        for id in photocraft_engine::cmd::hr_registry::ids() {
            // A menu row in `menu_catalog` (Unlock All Layers) is a place too: Search shows its menu path.
            let in_catalog = crate::menu_catalog::CATALOG.iter().any(|r| r.3 == id);
            if !internal(id) && !in_catalog && photocraft_engine::commands::find(id).is_some_and(|c| c.menu.is_empty()) {
                assert!(place(id).is_some(), "{id}: add its place to PLACES in hr_search.rs, or to INTERNAL with the reason");
            }
        }
    }

    #[test]
    fn every_vector_effect_and_roughen_is_listed() {
        let extras = extras(&HashSet::new());
        for e in hr_vector_fx_list::VECTOR_EFFECTS {
            assert!(extras.iter().any(|x| x.id == e.command), "{} missing from Search", e.command);
        }
        assert!(extras.iter().any(|x| x.id == "vector.fx.roughen"));
    }

    #[test]
    fn every_blur_type_has_a_row() {
        let rows = type_rows(photocraft_engine::cmd::hr_blur::GAUSSIAN);
        assert_eq!(rows.len(), photocraft_engine::cmd::hr_blur::TYPES.len());
        assert_eq!(split_type("filter.blur.gaussianBlur#zoom"), Some(("filter.blur.gaussianBlur", "zoom")));
        assert_eq!(split_type("filter.blur.gaussianBlur#nope"), None);
        assert!(type_rows("filter.distort.wave").is_empty());
    }

    #[test]
    fn internal_rows_are_fork_commands() {
        let ids = photocraft_engine::cmd::hr_registry::ids();
        for (id, why) in INTERNAL {
            assert!(!why.is_empty());
            assert!(ids.contains(id), "{id} is in INTERNAL but no longer a fork command: remove the row");
        }
    }
}
