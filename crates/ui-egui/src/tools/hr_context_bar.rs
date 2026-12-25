//! fork(menus-prompts): the contextual task bar for everything, not only the Crop tool (UPSTREAM.md › Contextual
//! task bar). It reuses upstream's bar (`widgets::task_bar`: grip, ⋯ menu, place) and fills it
//! with the next steps for what is being worked on: a selection, a layer mask, a path, a pixel,
//! vector, type or smart object layer, or several layers.
//!
//! - It stands in one place (the bottom centre of the canvas until it is dragged), the same for
//!   every situation, so it never jumps from object to object.
//! - Each action is a menu command run through `menus::invoke`; an action whose command is not
//!   enabled right now is left out, not greyed.
//! - ⋯ › Bar actions turns each action of the current situation on or off (kept per situation in
//!   `Panels::hr_task_bar_actions`), and Icons only drops the labels.
//! - It steps aside while the pointer is pressed on the canvas (painting, dragging), and does not
//!   show with the Crop tool (its own bar) or the Frame tool (its own bar), during a transform or
//!   under a dialog.

use photocraft_doc::LayerContent;
use serde_json::json;

use crate::PhotocraftApp;
use crate::canvas::ViewXform;
use crate::state::Tool;
use crate::widgets::task_bar;

/// What is being worked on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situation {
    Selection,
    Mask,
    Path,
    Several,
    Pixel,
    Vector,
    Type,
    Smart,
}

impl Situation {
    /// The key its Bar actions choices are kept under.
    pub fn key(self) -> &'static str {
        match self {
            Self::Selection => "selection",
            Self::Mask => "mask",
            Self::Path => "path",
            Self::Several => "several",
            Self::Pixel => "pixel",
            Self::Vector => "vector",
            Self::Type => "type",
            Self::Smart => "smart",
        }
    }
}

/// One action: a button running `cmd`, or a dropdown of `menu` rows (label, command). An empty
/// label shows the command's own name (through the label table, `hr_labels`, like the menus), so
/// a rename there shows here too; a label is written only where the bar says it shorter or
/// differently from the menu (the menu's "Layer Mask › Apply" is "Apply Mask" here).
struct Action {
    key: &'static str,
    label: &'static str,
    icon: &'static str,
    cmd: &'static str,
    menu: &'static [(&'static str, &'static str)],
    /// Shown until Bar actions turns it off; `false`: offered in Bar actions, off at first.
    on: bool,
    /// Drawn as its icon alone even with labels on.
    icon_only: bool,
    /// Runs in place of `cmd` (an action that is not a menu command), with whether it can run.
    special: Option<(Run, CanRun)>,
}

/// A special action: runs it.
type Run = fn(&mut PhotocraftApp) -> Result<(), String>;
/// A special action: whether it can run.
type CanRun = fn(&PhotocraftApp) -> bool;

const fn btn(key: &'static str, label: &'static str, icon: &'static str, cmd: &'static str) -> Action {
    Action { key, label, icon, cmd, menu: &[], on: true, icon_only: false, special: None }
}
const fn ico(key: &'static str, label: &'static str, icon: &'static str, cmd: &'static str) -> Action {
    Action { key, label, icon, cmd, menu: &[], on: true, icon_only: true, special: None }
}
const fn drop(key: &'static str, label: &'static str, icon: &'static str, menu: &'static [(&'static str, &'static str)]) -> Action {
    Action { key, label, icon, cmd: "", menu, on: true, icon_only: false, special: None }
}
const fn off(a: Action) -> Action {
    Action { on: false, ..a }
}

pub(crate) const MODIFY: &[(&str, &str)] =
    &[("", "select.modify.feather"), ("", "select.modify.expand"), ("", "select.modify.contract"), ("", "select.modify.smooth"), ("", "select.modify.border")];
const ADJUST: &[(&str, &str)] = &[
    ("Levels", "layer.newAdjustmentLayer.levels"),
    ("Curves", "layer.newAdjustmentLayer.curves"),
    ("Exposure", "layer.newAdjustmentLayer.exposure"),
    ("Brightness/Contrast", "layer.newAdjustmentLayer.brightnessContrast"),
    ("Hue/Saturation", "layer.newAdjustmentLayer.hueSaturation"),
    ("Vibrance", "layer.newAdjustmentLayer.vibrance"),
    ("Color Balance", "layer.newAdjustmentLayer.colorBalance"),
    ("Black & White", "layer.newAdjustmentLayer.blackWhite"),
    ("Photo Filter", "layer.newAdjustmentLayer.photoFilter"),
    ("Gradient Map", "layer.newAdjustmentLayer.gradientMap"),
];
const COMBINE: &[(&str, &str)] = &[
    ("", "layer.combineShapes.unite"),
    ("", "layer.combineShapes.subtractFrontShape"),
    ("", "layer.combineShapes.intersectShapeAreas"),
    ("", "layer.combineShapes.excludeOverlappingShapes"),
];
const ALIGN: &[(&str, &str)] = &[
    ("", "layer.align.leftEdges"),
    ("", "layer.align.horizontalCenters"),
    ("", "layer.align.rightEdges"),
    ("", "layer.align.topEdges"),
    ("", "layer.align.verticalCenters"),
    ("", "layer.align.bottomEdges"),
];
const DISTRIBUTE: &[(&str, &str)] = &[
    ("", "layer.distribute.horizontally"),
    ("", "layer.distribute.vertically"),
    ("", "layer.distribute.leftEdges"),
    ("", "layer.distribute.horizontalCenters"),
    ("", "layer.distribute.topEdges"),
    ("", "layer.distribute.verticalCenters"),
];

/// The Direct Selection tool's command, for Edit Anchors.
const EDIT_ANCHORS: &str = "tools.select.directSelection";

// fork(menus-prompts): with a selection the bar holds only Generative Fill's prompt (its lead) and Deselect;
// Fill, Content-Aware Fill, Modify, Invert, Mask, Layer via Copy and the AI settings sit in the
// selection tools' options at the top (`hr_selection_options`, UPSTREAM.md › Slim selection bar).
const SELECTION: &[Action] = &[ico("deselect", "", "x", "select.deselect")];
const MASK: &[Action] = &[
    ico("invert", "Invert Mask", "arrow-left-right", "image.adjustments.invert"),
    btn("selectAndMask", "Select and Mask", "lasso-select", "select.selectAndMask"),
    ico("enabled", "Disable or Enable Mask", "eye-off", "layer.layerMask.enabled"),
    ico("apply", "Apply Mask", "check", "layer.layerMask.apply"),
    ico("delete", "Delete Mask", "trash", "layer.layerMask.delete"),
];
const PATH: &[Action] = &[
    btn("simplify", "", "spline", "vector.simplify"),
    btn("smoothPath", "", "brush-cleaning", "vector.smooth"),
    ico("corner", "Make Corner", "convert-point", crate::hr_anchor_edit::MAKE_CORNER),
    ico("smooth", "Make Smooth", "chart-spline", crate::hr_anchor_edit::MAKE_SMOOTH),
    Action { special: Some((remove_anchors, can_remove_anchors)), ..ico("removeAnchors", "Remove Anchor Points", "pen-delete-anchor", "") },
    ico("cut", "Cut Path at Selected Anchor Points", "scissors", crate::hr_anchor_edit::CUT),
    ico("join", "Join", "link", crate::hr_anchor_edit::JOIN),
    btn("toShape", "Path to Shape", "vector-shape", "path.toShape"),
    btn("toPath", "Shape to Path", "pen-tool", crate::hr_anchor_edit::SHAPE_TO_PATH),
    ico("toSelection", "Make Selection", "lasso", "path.toSelection"),
    drop("combine", "Combine", "path-op-combine", COMBINE),
    off(ico("transform", "Free Transform Path", "scaling", "path.transform")),
    off(ico("fillPath", "Fill Path…", "paint-bucket", "path.fill")),
    off(ico("strokePath", "Stroke Path…", "circle-dashed", "path.stroke")),
    off(ico("vectorMask", "Create Vector Mask", "layer-mask", "layer.vectorMask.fromPath")),
];
const SEVERAL: &[Action] = &[
    drop("align", "Align", "align-edge-left", ALIGN),
    drop("distribute", "Distribute", "distribute-horizontal", DISTRIBUTE),
    btn("group", "Group", "folder-plus", "layer.groupLayers"),
    ico("merge", "", "layers", "layer.mergeLayers"),
    ico("smart", "", "square-dashed", "layer.smartObjects.convertToSmartObject"),
    off(ico("link", "", "link", "layer.linkLayers")),
];
const PIXEL: &[Action] = &[
    btn("subject", "Select Subject", "scan", "select.subject"),
    btn("removeBackground", "Remove Background", "eraser-background", "layer.removeBackground"),
    drop("adjust", "Adjustment Layer", "adjustment-layer", ADJUST),
    ico("addMask", "Add Mask", "layer-mask", "layer.layerMask.revealAll"),
    ico("transform", "", "scaling", "edit.freeTransform"),
    off(ico("duplicate", "", "copy", "layer.duplicate")),
    off(ico("smart", "", "square-dashed", "layer.smartObjects.convertToSmartObject")),
];
const VECTOR: &[Action] = &[
    btn("editAnchors", "Edit Anchors", "direct-select", EDIT_ANCHORS),
    drop("combine", "Combine", "path-op-combine", COMBINE),
    ico("simplify", "", "spline", "vector.simplify"),
    ico("toPath", "Shape to Path", "pen-tool", crate::hr_anchor_edit::SHAPE_TO_PATH),
    ico("join", "Join", "link", crate::hr_anchor_edit::JOIN),
    ico("transform", "", "scaling", "edit.freeTransform"),
    off(ico("duplicate", "", "copy", "layer.duplicate")),
    off(ico("rasterize", "Rasterize", "grid-3x3", "layer.rasterize.layer")),
    off(ico("addMask", "Add Mask", "layer-mask", "layer.layerMask.revealAll")),
];
const TYPE: &[Action] = &[
    // Only the one that applies shows: the other's command is disabled, so it hides.
    btn("toPoint", "To Point Text", "type", "type.convertToPointText"),
    btn("toParagraph", "To Paragraph Text", "text-cursor", "type.convertToParagraphText"),
    ico("warp", "Warp Text", "text-warp", "type.warpText"),
    btn("toShape", "", "vector-shape", "type.convertToShape"),
    ico("transform", "", "scaling", "edit.freeTransform"),
    ico("character", "Character and Paragraph panels", "panels-top-left", "window.panel.character"),
    off(ico("duplicate", "", "copy", "layer.duplicate")),
    off(ico("rasterize", "Rasterize Type", "grid-3x3", "type.rasterizeTypeLayer")),
];
const SMART: &[Action] = &[
    btn("edit", "", "maximize-2", "layer.smartObjects.editContents"),
    ico("replace", "", "image", "layer.smartObjects.replaceContents"),
    ico("toLayers", "", "layers", "layer.smartObjects.convertToLayers"),
    ico("transform", "", "scaling", "edit.freeTransform"),
    off(ico("rasterize", "", "grid-3x3", "layer.smartObjects.rasterize")),
];

fn actions(s: Situation) -> &'static [Action] {
    match s {
        Situation::Selection => SELECTION,
        Situation::Mask => MASK,
        Situation::Path => PATH,
        Situation::Several => SEVERAL,
        Situation::Pixel => PIXEL,
        Situation::Vector => VECTOR,
        Situation::Type => TYPE,
        Situation::Smart => SMART,
    }
}

/// What is being worked on now, or `None` where this bar shows nothing.
pub fn situation(app: &PhotocraftApp) -> Option<Situation> {
    let st = app.session.active()?;
    if st.doc.selection.is_some() {
        return Some(Situation::Selection);
    }
    if matches!(app.ui.tool, Tool::Pen | Tool::FreeformPen | Tool::CurvaturePen | Tool::PathSelection | Tool::DirectSelection) {
        return Some(Situation::Path);
    }
    if st.selected_layers().len() > 1 {
        return Some(Situation::Several);
    }
    let layer = st.doc.layer(st.active_layer?)?;
    if app.session.tools.mask_targeted && layer.mask.is_some() {
        return Some(Situation::Mask);
    }
    Some(match &layer.content {
        LayerContent::Raster(_) => Situation::Pixel,
        LayerContent::Shape(_) => Situation::Vector,
        LayerContent::Group(_) if photocraft_engine::hr_vector_layer::is_vector_layer(layer) => Situation::Vector,
        LayerContent::Text(_) => Situation::Type,
        LayerContent::Smart(_) => Situation::Smart,
        _ => return None,
    })
}

/// Whether the bar may show at all now (before looking at the situation).
fn wanted(app: &PhotocraftApp) -> bool {
    app.ui.panels.context_task_bar
        && app.ui.dialogs.is_empty()
        && app.ui.transform.is_none()
        && !matches!(app.ui.tool, Tool::Crop | Tool::Frame)
        && app.session.active().is_some()
}

/// Whether the bar shows the active text layer's font, size, alignment and colour, so the options
/// bar leaves them out. It stays true while the bar steps aside for a press or a dialog.
pub fn shows_type(app: &PhotocraftApp, ctx: &egui::Context) -> bool {
    app.ui.panels.context_task_bar && situation(app) == Some(Situation::Type) && ctx.data(|d| d.get_temp::<egui::Rect>(rect_id()).is_some())
}

#[cfg(test)]
pub fn drawn_for_test(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(rect_id(), egui::Rect::ZERO));
}

/// Whether `a` shows: its default, or what Bar actions set for it in this situation.
fn shown(app: &PhotocraftApp, s: Situation, a: &Action) -> bool {
    app.ui.panels.hr_task_bar_actions.get(s.key()).and_then(|m| m.get(a.key)).copied().unwrap_or(a.on)
}

/// Whether `a` can run now: its command, or any of its dropdown's rows, is enabled.
fn enabled(app: &PhotocraftApp, a: &Action) -> bool {
    if let Some((_, ok)) = a.special {
        return ok(app);
    }
    if a.cmd == EDIT_ANCHORS {
        return true;
    }
    if let Some(ok) = path_rule(app, a.cmd) {
        return ok;
    }
    if a.menu.is_empty() { crate::menus::is_enabled(app, a.cmd) } else { a.menu.iter().any(|(_, c)| crate::menus::is_enabled(app, c)) }
}

/// The path actions that depend on what the path tools are working on, as the canvas right-click
/// menu decides them: Path to Vector only for a work or saved path (or a path being drawn), never
/// for a vector shape's own path, which gets Vector to Path instead; Fill/Stroke Path and Create
/// Vector Mask only where they can act. `None` for every other command.
fn path_rule(app: &PhotocraftApp, cmd: &str) -> Option<bool> {
    let st = app.session.active()?;
    let name = crate::vector_ui::active_path_name(app);
    let pending = app.ui.pen.as_ref().is_some_and(|p| p.knots.len() >= 2);
    let pending_layer = pending && (app.ui.tool_options.vector_mode == "shape" || app.ui.vector_mask_target);
    let has_path = pending || name.is_some();
    // A work or saved path (shown or selected in the Paths panel) is what path commands act on.
    let document_path = name.as_deref().is_some_and(|n| n != "layer");
    let layer = st.active_layer.and_then(|id| st.doc.layer(id));
    let locked = layer.is_some_and(|l| st.doc.effective_locks(l.id).all);
    Some(match cmd {
        "path.toShape" => has_path && !pending_layer && (pending || document_path),
        // With a path tool on a work or saved path, that path is the target, not the shapes.
        crate::hr_anchor_edit::SHAPE_TO_PATH => {
            !(document_path && situation(app) == Some(Situation::Path)) && crate::hr_anchor_edit::shape_to_path_enabled(app)
        }
        "layer.vectorMask.fromPath" => has_path && !pending_layer && !locked && layer.is_some_and(|l| !photocraft_engine::hr_vector_layer::is_vector_kind(l)),
        "path.fill" | "path.stroke" => has_path && !pending_layer && !locked && layer.is_some_and(|l| matches!(l.content, LayerContent::Raster(_))),
        _ => return None,
    })
}

/// The id the last drawn bar's rect is kept under, to tell a press on it from one on the canvas.
fn rect_id() -> egui::Id {
    egui::Id::unique("hr-context-bar-rect")
}

/// The id under which whether the current press started on the bar is kept.
fn press_id() -> egui::Id {
    egui::Id::unique("hr-context-bar-press")
}

/// Draws the bar on the active document's tile (the canvas's overlay pass calls it).
pub fn draw(app: &mut PhotocraftApp, ui: &mut egui::Ui, xf: &ViewXform) {
    if !wanted(app) {
        return;
    }
    let Some(sit) = situation(app) else { return };
    let ctx = ui.ctx().clone();
    // Step aside while the pointer is pressed on the canvas (painting, dragging, marquee). Where
    // a press started is decided once, when it starts: a press on the bar (its grip being
    // dragged) or on its menus keeps it shown however far it moves.
    let last: Option<egui::Rect> = ctx.data(|d| d.get_temp(rect_id()));
    let (pressed, down, origin) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_down(), i.pointer.press_origin()));
    if pressed {
        // On the bar, or on anything floating over the canvas (its dropdowns and ⋯ menu).
        let on_bar =
            origin.is_some_and(|p| last.is_some_and(|r| r.expand(4.0).contains(p)) || ctx.layer_id_at(p).is_some_and(|l| l.order != egui::Order::Background));
        ctx.data_mut(|d| d.insert_temp(press_id(), on_bar));
    }
    let on_bar: bool = ctx.data(|d| d.get_temp(press_id())).unwrap_or(false);
    let working = down && !on_bar && origin.is_some_and(|p| xf.rect.contains(p));
    if working {
        return;
    }
    let list: Vec<&'static Action> = actions(sit).iter().filter(|a| shown(app, sit, a) && enabled(app, a)).collect();
    let icons_only = app.ui.panels.hr_task_bar_icons_only;
    let mut rows = vec![task_bar::HrRow { key: "iconsOnly".into(), label: tl!("Icons only").into(), checked: Some(icons_only), in_actions: false }];
    for a in actions(sit) {
        rows.push(task_bar::HrRow {
            key: format!("action:{}", a.key),
            label: name(a.label, a.cmd).to_owned(),
            checked: Some(shown(app, sit, a)),
            in_actions: true,
        });
    }
    rows.push(task_bar::HrRow { key: "resetActions".into(), label: tl!("Reset bar actions").into(), checked: None, in_actions: false });

    let mut run: Option<&'static Action> = None;
    let mut menu_pick: Option<&'static str> = None;
    let mut place = app.ui.panels.task_bar;
    let shown_bar = task_bar::show(&ctx, &mut place, xf.rect, xf.rect, |ui, more| {
        more.hr_rows = rows;
        // The live controls of the situation first (the options bar's own), then its actions.
        if lead(app, ui, sit) && !list.is_empty() {
            crate::widgets::vline(ui, 20.0);
        }
        for a in &list {
            if a.menu.is_empty() {
                if button(ui, a, icons_only).clicked() {
                    run = Some(a);
                }
            } else {
                let r = button(ui, a, icons_only);
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_min_width(170.0);
                    for (label, cmd) in a.menu {
                        if ui.add_enabled(crate::menus::is_enabled(app, cmd), egui::Button::new(name(label, cmd))).clicked() {
                            menu_pick = Some(*cmd);
                            ui.close();
                        }
                    }
                });
            }
        }
        more.show(ui);
    });
    app.ui.panels.task_bar = place;
    let Some(shown_bar) = shown_bar else { return };
    ctx.data_mut(|d| d.insert_temp(rect_id(), shown_bar.rect));
    if shown_bar.hide {
        app.ui.panels.context_task_bar = false;
        return;
    }
    let r = shown_bar.rect;
    app.ui.task_bar_shown = Some([r.min.x, r.min.y, r.max.x, r.max.y]);
    if let Some(key) = shown_bar.hr_picked {
        pick(app, sit, &key);
    }
    let res = match (run, menu_pick) {
        (Some(Action { special: Some((f, _)), .. }), _) => f(app),
        (Some(a), _) => crate::menus::invoke(app, &ctx, a.cmd, json!({})).map(|_| ()),
        (None, Some(cmd)) => crate::menus::invoke(app, &ctx, cmd, json!({})).map(|_| ()),
        (None, None) => Ok(()),
    };
    {
        if let Err(e) = res {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

/// The situation's live controls before its actions; whether it drew any.
fn lead(app: &mut PhotocraftApp, ui: &mut egui::Ui, sit: Situation) -> bool {
    match sit {
        Situation::Type => {
            ui.push_id("hr-bar-type", |ui| crate::type_tool::hr_compact_bar(app, ui));
            true
        }
        Situation::Vector => {
            ui.push_id("hr-bar-shape", |ui| crate::shape_options::options_bar(app, ui, Tool::PathSelection, true));
            true
        }
        Situation::Path => {
            // The Corner radius field while corners are selected (it draws its own divider).
            ui.push_id("hr-bar-corners", |ui| crate::hr_live_corners::options_field(app, ui));
            false
        }
        Situation::Mask => mask_fields(app, ui),
        // fork(menus-prompts, generative-fill): Generative Fill's prompt with a selection, its variants on a Generative layer.
        Situation::Selection => ui.push_id("hr-bar-genfill", |ui| crate::hr_genfill_ui::bar(app, ui, true)).inner,
        Situation::Pixel => ui.push_id("hr-bar-genfill", |ui| crate::hr_genfill_ui::bar(app, ui, false)).inner,
        _ => false,
    }
}

/// The targeted layer mask's Density and Feather, as the Properties panel edits them (one undo
/// step per drag or typed value).
fn mask_fields(app: &mut PhotocraftApp, ui: &mut egui::Ui) -> bool {
    let Some((document, layer, density, feather)) = app.session.active().and_then(|st| {
        let l = st.doc.layer(st.active_layer?)?;
        let m = l.mask.as_ref()?;
        Some((st.doc.id.0, l.id.0, m.density, m.feather))
    }) else {
        return false;
    };
    // A new history step per press: values typed or dragged in one gesture coalesce.
    let key = ui.scope_id().with("hr-bar-mask-gesture");
    let pressed = ui.input(|i| i.pointer.any_pressed());
    let gesture = ui.data_mut(|d| {
        let g = d.get_temp_mut_or_default::<u64>(key);
        if pressed {
            *g = g.wrapping_add(1);
        }
        *g
    });
    for (field, label, mut value, max, unit) in [("density", tl!("Density:"), density * 100.0, 100.0, "%"), ("feather", tl!("Feather:"), feather, 1000.0, "px")]
    {
        crate::panels::opt_label(ui, label);
        if crate::widgets::value_field(ui, &mut value, 0.0..=max, unit, 58.0).accessible_name(label).changed() {
            let mut params = json!({"document": document, "layer": layer, "coalesce": format!("hr-bar-mask:{document}:{layer}:{field}:{gesture}")});
            params[field] = json!(value);
            if let Err(e) = app.run("layer.layerMask.edit", params) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
    }
    true
}

/// Remove Anchor Points: what Delete removes with anchors selected.
fn remove_anchors(app: &mut PhotocraftApp) -> Result<(), String> {
    crate::hr_anchor_edit::delete(app)
}

fn can_remove_anchors(app: &PhotocraftApp) -> bool {
    crate::hr_anchor_edit::delete_applies(app)
}

/// A ⋯ menu row of ours was picked.
fn pick(app: &mut PhotocraftApp, sit: Situation, key: &str) {
    let p = &mut app.ui.panels;
    if key == "iconsOnly" {
        p.hr_task_bar_icons_only = !p.hr_task_bar_icons_only;
    } else if key == "resetActions" {
        p.hr_task_bar_actions.remove(sit.key());
    } else if let Some(k) = key.strip_prefix("action:")
        && let Some(a) = actions(sit).iter().find(|a| a.key == k)
    {
        let now = p.hr_task_bar_actions.get(sit.key()).and_then(|m| m.get(a.key)).copied().unwrap_or(a.on);
        let m = p.hr_task_bar_actions.entry(sit.key().to_owned()).or_default();
        if !now == a.on {
            m.remove(a.key);
        } else {
            m.insert(a.key.to_owned(), !now);
        }
        if m.is_empty() {
            p.hr_task_bar_actions.remove(sit.key());
        }
    }
}

/// One action's button: icon and label, or the icon alone (with its label as tooltip); a dropdown
/// gets a chevron.
fn button(ui: &mut egui::Ui, a: &Action, icons_only: bool) -> egui::Response {
    let t = crate::theme::Tokens::get(ui.ctx());
    if (icons_only || a.icon_only) && a.menu.is_empty() {
        return crate::icons::button_with_icon_size_tip(ui, a.icon, task_bar::BUTTON, 16.0, false, name(a.label, a.cmd), true);
    }
    let mut atoms = egui::Atoms::default();
    atoms.push_right(crate::icons::image(a.icon, 16.0, t.icon));
    if !icons_only {
        atoms.push_right(name(a.label, a.cmd).to_owned());
    }
    if !a.menu.is_empty() {
        atoms.push_right(crate::icons::image("chevron-down", 12.0, t.icon));
    }
    let r = ui.add(egui::Button::new(atoms).min_size(egui::vec2(0.0, task_bar::BUTTON)));
    if icons_only { r.on_hover_text(name(a.label, a.cmd)) } else { r }
}

/// The label in the UI language (English is the key).
fn tl_dyn(s: &'static str) -> &'static str {
    crate::i18n::t(s)
}

/// The name shown for a button or dropdown row: its own `label`, or when that is empty the name
/// the menus show for `cmd`.
fn name(label: &'static str, cmd: &'static str) -> &'static str {
    if !label.is_empty() {
        return tl_dyn(label);
    }
    let code = crate::menu_catalog::CATALOG
        .iter()
        .find(|c| c.3 == cmd)
        .map(|c| c.1)
        .or_else(|| photocraft_engine::commands::find(cmd).map(|c| c.label))
        .unwrap_or(cmd);
    crate::i18n::tr_id(crate::i18n::current(), cmd, code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "fork(upstream-fixes): checks upstream UI that Photo replaced or changed on purpose (2026-12-06 audit, UPSTREAM.md › Tests)"]
    fn action_keys_are_unique_per_situation() {
        for s in
            [Situation::Selection, Situation::Mask, Situation::Path, Situation::Several, Situation::Pixel, Situation::Vector, Situation::Type, Situation::Smart]
        {
            let keys: Vec<_> = actions(s).iter().map(|a| a.key).collect();
            let mut sorted = keys.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), keys.len(), "{s:?}: {keys:?}");
            assert!(actions(s).iter().all(|a| a.cmd.is_empty() != a.menu.is_empty()), "{s:?}: a button or a dropdown");
        }
    }
}
