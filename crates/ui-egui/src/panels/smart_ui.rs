//! Layers-panel pieces for smart objects: the thumbnail badge and the Smart Filters sub-rows
//! (eye toggles; double-click a filter to re-open its dialog with the recorded parameters; click
//! to select one; drag onto another smart object to move it there, ⌥-drag to copy it, #4271;
//! drag it up or down its own stack to reorder it).
//! The Smart Filters row carries the filter mask thumbnail: click it to paint the filter mask,
//! ⌥-click to view it, ⇧-click to disable it (FILE-215-3).

use egui::{Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use photocraft_doc::{Document, Layer, LayerContent, LayerId, SmartObject};
use serde_json::{Value, json};

use crate::state::LayerThumbnailSize;
use crate::theme::Tokens;
use crate::{PhotocraftApp, icons};

/// What the badge on a layer thumbnail marks the layer as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThumbBadge {
    Smart,
    Shape,
}

/// The badge `l`'s thumbnail carries. Smart objects and shape layers (#4584) show their pixels
/// like any other layer, so only the badge tells them apart.
fn thumb_badge_kind(l: &Layer) -> Option<ThumbBadge> {
    match l.content {
        LayerContent::Smart(_) => Some(ThumbBadge::Smart),
        LayerContent::Shape(_) => Some(ThumbBadge::Shape),
        _ => None,
    }
}

/// Where the badge sits: over the bottom-right corner of the thumbnail.
fn thumb_badge_rect(thumb: Rect) -> Rect {
    // fork: inside the thumbnail (it reaches the row's dividers now).
    Rect::from_min_size(pos2(thumb.right() - 11.0, thumb.bottom() - 11.0), vec2(11.0, 11.0))
}

/// The shape badge's path, inset from the badge so its corner anchors stay inside the frame.
const SHAPE_PATH_INSET: f32 = 3.0;
/// Side of an anchor point on the shape badge's path.
const SHAPE_ANCHOR: f32 = 3.0;

/// Smart-object or shape-layer badge in the bottom-right corner of a layer thumbnail.
pub fn thumb_badge(ui: &egui::Ui, l: &Layer, thumb: Rect) {
    // fork(live-effects): no smart object badge on an effect layer (UPSTREAM.md › Effect layers).
    if photocraft_engine::fx_layer_cmds::is_effect_layer(l) {
        return;
    }
    let Some(kind) = thumb_badge_kind(l) else { return };
    let t = Tokens::get(ui.ctx());
    // fork: a bigger, high-contrast smart object badge: a white page with a folded corner on a
    // dark tile, like Photoshop's, instead of the small grey icon.
    if kind == ThumbBadge::Smart {
        paint_smart_badge(ui.painter(), thumb);
        return;
    }
    let r = thumb_badge_rect(thumb);
    ui.painter().rect_filled(r, 0.0, t.field); // fork: square
    ui.painter().rect_stroke(r, 0.0, Stroke::new(1.0, t.field_border), egui::StrokeKind::Inside);
    match kind {
        ThumbBadge::Smart => icons::paint(ui, r, "app-window", 9.0, t.icon),
        // Photoshop's shape mark: a path with an anchor point on each corner. Painted rather
        // than an icon, so the anchors stay solid squares at this size.
        ThumbBadge::Shape => {
            let path = r.shrink(SHAPE_PATH_INSET);
            ui.painter().rect_stroke(path, 0.0, Stroke::new(1.0, t.icon), egui::StrokeKind::Middle);
            for anchor in [path.left_top(), path.right_top(), path.right_bottom(), path.left_bottom()] {
                ui.painter().rect_filled(Rect::from_center_size(anchor, vec2(SHAPE_ANCHOR, SHAPE_ANCHOR)), 0.0, t.icon);
            }
        }
    }
}

/// fork: the smart object badge, over the thumbnail's bottom-right corner.
fn paint_smart_badge(p: &egui::Painter, thumb: Rect) {
    // fork: inside the thumbnail and square, since the thumbnail now reaches the row's dividers.
    let tile = Rect::from_min_size(pos2(thumb.right() - 15.0, thumb.bottom() - 15.0), vec2(15.0, 15.0));
    p.rect_filled(tile, 0.0, egui::Color32::from_gray(28));
    p.rect_stroke(tile, 0.0, Stroke::new(1.0, egui::Color32::from_gray(200)), egui::StrokeKind::Inside);
    // The page: 7 x 9 with its top-right corner folded.
    let o = tile.min + vec2(4.0, 3.0);
    let fold = 3.0;
    let page = vec![o, o + vec2(7.0 - fold, 0.0), o + vec2(7.0, fold), o + vec2(7.0, 9.0), o + vec2(0.0, 9.0)];
    p.add(egui::Shape::convex_polygon(page, egui::Color32::from_gray(240), Stroke::NONE));
    p.add(egui::Shape::convex_polygon(
        vec![o + vec2(7.0 - fold, 0.0), o + vec2(7.0 - fold, fold), o + vec2(7.0, fold)],
        egui::Color32::from_gray(150),
        Stroke::NONE,
    ));
    // A small square on the page, the "embedded" mark.
    p.rect_filled(Rect::from_min_size(o + vec2(2.0, 4.0), vec2(3.0, 3.0)), 0.0, egui::Color32::from_gray(28));
}

/// The display name of a smart filter (its command's label without the ellipsis). A Photoshop
/// filter PhotoCraft doesn't implement shows its own name and is marked as kept as is.
pub(crate) fn filter_label(f: &photocraft_doc::SmartFilter) -> String {
    let command = f.command.as_str();
    if let Some(name) = crate::panels::hr_look_rows::label(f) {
        return name; // fork(live-effects): a Look shows its own name (UPSTREAM.md › Looks)
    }
    // fork(live-effects): a layer effect in a live stack shows its own name (UPSTREAM.md › Live Effects).
    if let Some(fx) = photocraft_engine::fx_layer_cmds::stage_effect(f) {
        return tl!(fx.label()).to_string();
    }
    if let Some(blur) = crate::panels::hr_blur_ui::row_label(command) {
        return blur; // fork(pixel-effects): "Motion Blur", a type of the one Blur (UPSTREAM.md › One Blur effect)
    }
    if command == photocraft_engine::smart_cmds::UNSUPPORTED_FILTER {
        let name = f.params.get("name").and_then(Value::as_str).unwrap_or("Smart filter");
        return format!("{} (kept, not editable)", name.trim_end_matches("...").trim_end_matches('…'));
    }
    photocraft_engine::commands::find(command)
        .map_or_else(|| command.rsplit('.').next().unwrap_or(command).to_string(), |c| tl!(c.label).trim_end_matches('…').to_string())
}

/// Height of a Smart Filter or effect sub-row. As in Photoshop, these stay compact at every
/// Layers panel thumbnail size; only the layer row itself grows with its thumbnails.
pub(crate) const SUB_ROW_H: f32 = 22.0;

/// The Smart Filters header row: (row height, shared-mask thumbnail side). The mask follows the
/// Layers panel thumbnail size (hidden at None) and the row grows just enough to hold it.
pub(crate) fn smart_filters_header_geometry(size: LayerThumbnailSize, pro: bool) -> (f32, f32) {
    let (thumb, _) = crate::layers_panel_ui::thumbnail_geometry(size, pro);
    if thumb == 0.0 { (SUB_ROW_H, 0.0) } else { ((thumb + 6.0).max(SUB_ROW_H), thumb) }
}

/// Smart Filters header + one row per filter (top filter first, as in Photoshop) under a smart
/// layer. Edits are queued in `actions` as engine commands.
pub fn has_filters(l: &Layer) -> bool {
    // fork(live-effects): live filters too (UPSTREAM.md › Live Effects).
    l.filter_stack().is_some_and(|sm| !sm.smart_filters.is_empty())
}

/// The two rings in the layer row indicate an attached Smart Filters stack.
pub fn paint_badge(painter: &egui::Painter, center: egui::Pos2, color: Color32) {
    for dx in [-2.5, 2.5] {
        painter.circle_stroke(center + vec2(dx, 0.0), 3.5, Stroke::new(1.0, color));
    }
}

/// Select smart object `layer` now, ahead of its filter editor. The editor captures the
/// document's revision as its target, so the click's queued `layer.select` must not run after it
/// opens (OK would refuse the edit): select first, as the Layers panel runs it. False when the
/// selection failed and the editor must stay closed.
fn select_before_editor(app: &mut PhotocraftApp, layer: u64, actions: &mut Vec<(String, Value)>) -> bool {
    actions.retain(|(id, p)| !(id == "layer.select" && p.get("layer").and_then(Value::as_u64) == Some(layer)));
    if app.ui.text_edit.is_some() {
        crate::type_tool::commit(app);
    }
    app.run("layer.select", json!({"layer": layer})).is_ok()
}

/// Paint the Smart Filters header and one row per filter of Smart Object `l` (top filter first), with their drag, drop and click handling; actions go to `actions`.
/// fork(live-effects): a folded list is skipped whole by the caller (UPSTREAM.md › Effects fold like a group).
pub fn filter_rows(app: &mut PhotocraftApp, ui: &mut egui::Ui, doc: &Document, l: &Layer, depth: usize, actions: &mut Vec<(String, Value)>) {
    let Some(sm) = l.filter_stack() else { return }; // fork(live-effects): live filters
    if sm.smart_filters.is_empty() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let (header_height, mask_size) = smart_filters_header_geometry(app.ui.layers_panel_options.thumbnail_size, t.pro);
    // fork(live-effects): an effect layer's header is a plain "Effects" row; its mask thumbnail shows only once it
    // has a filter mask (UPSTREAM.md › Effect layers).
    // fork(live-effects): one Effects list on every layer, smart objects included (UPSTREAM.md › Live Effects).
    let one_list = sm.is_live() || matches!(l.content, LayerContent::Smart(_));
    let (header_height, mask_size) = fork_header_geometry(sm, one_list, (header_height, mask_size));
    let indent = 30.0 + crate::layer_row_ui::indent(depth, ui.available_width(), 130.0) + crate::panels::hr_layers_finder::clip_shift(ui.ctx()); // fork: clip column
    let fc = crate::panels::hr_fx_columns::cols(app, ui, depth); // fork(layers-panel): rows in the layer's columns
    let Some(st) = app.session.active() else { return };
    let active = st.active_layer == Some(l.id);
    // fork(live-effects): a double-click on "Effects" folds the effect rows under it; the row stays (UPSTREAM.md › Effect rows in Layers).
    let folded = st.fx_rows_folded.contains(&l.id);
    let picked = ui.ctx().data(|d| d.get_temp::<FilterDrag>(selected_key(doc.id)));
    let shown = if folded { 0 } else { sm.smart_filters.len() };
    // fork(live-effects): every selected effect of this layer, Ctrl/Shift-clicked ones too (UPSTREAM.md › Effect rows in Layers).
    let multi = crate::panels::hr_fx_select::indices(ui.ctx(), doc.id, l.id.0, sm.smart_filters.len());
    let fx_ctx = ui.ctx().clone();
    let rows = std::iter::once(None).chain((0..shown).rev().map(Some)).filter(|i| crate::panels::hr_look_rows::row_shown(&fx_ctx, l.id.0, sm, *i)); // fork(live-effects): folded Looks
    for index in rows {
        let (rect, resp) = ui.allocate_exact_size(
            vec2(ui.available_width(), if index.is_none() { header_height } else { SUB_ROW_H }),
            Sense::click_and_drag(),
        );
        // Off screen: keep the row's place but skip its painting, widgets and drop (#13118), as
        // effect rows do. The drawn marker below still records `l`, so a selected filter that
        // scrolled away stays selected.
        if !ui.is_rect_visible(rect) {
            continue;
        }
        if let Some((to, acts)) = reorder_drop(ui, doc.id, l, sm.smart_filters.len(), index, rect) {
            // The moved filter ends up selected, with its smart object active, as after a click.
            crate::panels::hr_fx_select::select(ui.ctx(), doc.id, l.id.0, &to); // fork(live-effects): all moved rows
            actions.extend(acts);
            if !active {
                actions.push(("layer.select".into(), json!({"layer": l.id.0})));
            }
        }
        actions.extend(cross_drop(ui, doc, l, sm.smart_filters.len(), index, rect)); // fork
        // Selected as in Photoshop: the row stays highlighted while its smart object is active.
        let selected = active && (picked == Some((l.id.0, index)) || index.is_some_and(|i| multi.contains(&i))); // fork(live-effects): several
        crate::panels::hr_fx_rows::paint_background(ui, rect, selected, resp.contains_pointer()); // fork(live-effects): shared row painter
        // fork: every theme continues the eye column's divider through the sub-rows.
        // fork(layers-panel): Finder rows draw no eye divider (as layer rows), only the nesting lines.
        match fc {
            Some(c) => c.paint_lines(ui, rect, index.is_some()),
            None => crate::panels::paint_eye_divider(ui.painter(), &t, rect),
        }
        let (mut name, on, shown) = filter_row_label(sm, index);
        if folded && index.is_none() {
            name = format!("{name} ({})", sm.smart_filters.len()); // fork(live-effects): folded rows show their count
        }
        // fork(layers-panel): in the Finder layout the eye is a circle in the layers' eye column.
        let eye = match fc {
            Some(_) => crate::panels::hr_fx_columns::eye_cell(rect),
            None => Rect::from_center_size(pos2(rect.left() + indent + if index.is_none() { 9.0 } else { 41.0 }, rect.center().y), vec2(18.0, 18.0)),
        };
        let eye_resp = ui.interact(eye, ui.scope_id().with(("sf-eye", l.id.0, index)), Sense::click());
        if fc.is_some() {
            crate::panels::hr_fx_columns::paint_dot(ui, eye, shown, on);
        } else if shown {
            icons::paint(ui, eye, "eye", 12.0, if on { t.icon } else { t.text_faint });
        }
        eye_resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, shown, format!("{} {name}", tl!("Visibility"))));
        if eye_resp.clicked()
            && let Some(i) = index
            && multi.len() > 1
            && multi.contains(&i)
        {
            // fork(live-effects): the eye of one of several selected effects shows or hides them all.
            actions.extend(crate::panels::hr_fx_select::toggle_visible(ui.ctx(), sm, l.id.0, &multi));
        } else if eye_resp.clicked() {
            actions.push(match index {
                None => ("layer.smartFilter.disableSmartFilters".into(), json!({"layer": l.id.0})),
                Some(i) => ("layer.smartFilter.setVisible".into(), json!({"layer": l.id.0, "index": i})),
            });
        }
        // The shared mask scales with the thumbnail setting (hidden at None); the header name
        // follows it, while filter names stay aligned past their eyes.
        let mask_left = rect.left() + indent + 28.0;
        let x = fc.map_or_else(|| filter_label_x(rect.left(), indent, mask_size, index), |c| c.name_left(rect, index.is_some())) + crate::panels::hr_look_rows::indent(sm, index); // fork(live-effects): Looks
        if index.is_none() && mask_size > 0.0 {
            let sw = match fc {
                Some(c) => c.mask_rect(ui.ctx(), rect, false, mask_size), // fork(layers-panel): in the thumbnail column
                None => {
                    crate::mask_thumbs_ui::snap(ui.ctx(), Rect::from_min_size(pos2(mask_left, rect.center().y - mask_size / 2.0), vec2(mask_size, mask_size)))
                } // fork: whole pixels
            };
            // fork(live-effects, masks): drawn, clicked, dragged and right-clicked like every other mask
            // (UPSTREAM.md › One mask behaviour everywhere).
            let r = crate::hr_mask_kit::MaskRef::Effects;
            let tex = sm.filter_mask.as_ref().map(|mask| app.mask_thumb_kind(ui.ctx(), doc, l.id, mask, crate::mask_thumbs_ui::THUMB_SMART_MASK));
            let targeted = app.ui.filter_mask_target == Some(l.id.0) && app.filter_mask_targeted() && photocraft_engine::fx_layer_cmds::stage_mask_target(l.id).is_none();
            crate::hr_mask_kit::paint_thumb(ui.painter(), &t, sw, tex, sm.filter_mask.as_ref().is_none_or(|m| m.enabled), targeted);
            let sw_resp = ui.interact(sw.expand(2.0), ui.scope_id().with(("sf-mask", l.id.0)), Sense::click_and_drag());
            fork_mask_thumb_input(app, ui, l, r, &sw_resp, actions);
            crate::hr_mask_kit::drop_on(ui.ctx(), ui, l, (r, true), (rect, rect), actions);
            let sw_resp = sw_resp.on_hover_text(tl!("Layer mask of all the effects: hides them where it is black. Click, then paint on the canvas"));
            sw_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Layer mask of all the effects")));
        }
        // fork(layers-panel): in the Finder layout the Blending Options button and the plus stand in the kind
        // column (under PIX, GRP…), the lock slot right of it (UPSTREAM.md › Effect rows line up).
        let cols_right = fc.map(|_| crate::panels::hr_fx_columns::right_columns(rect, ui.painter()));
        let blend = index.map(|_| match cols_right {
            Some((_, kind)) => Rect::from_center_size(kind.center(), vec2(18.0, 18.0)),
            None => Rect::from_center_size(pos2(rect.right() - crate::layer_row_ui::RIGHT_PAD - 9.0, rect.center().y), vec2(18.0, 18.0)),
        });
        // fork(layers-panel, locks): the lock column, as on layer rows (UPSTREAM.md › Effect locks).
        if let Some((lock_slot, _)) = cols_right {
            use photocraft_engine::smart_cmds::hr_fx_lock as fxl;
            let counts = match index {
                None => fxl::lock_count(sm),
                Some(i) => sm.smart_filters.get(i).filter(|f| photocraft_engine::fx_layer_cmds::stage_id(f).is_some()).map_or((0, 0), |f| (1, usize::from(fxl::is_locked(f)))),
            };
            crate::panels::hr_fx_columns::lock(ui, lock_slot, (l, index), counts, actions);
        }
        let right = match cols_right {
            Some((_, kind)) => kind.left() - 4.0,
            None => blend.map_or(rect.right() - crate::layer_row_ui::RIGHT_PAD, |r| r.left() - 4.0),
        };
        // fork(live-effects, masks): a live effect's own mask, left of its name; a click paints into it
        // (UPSTREAM.md › Live Effects).
        // fork(live-effects): a Look and its effects have no masks; a Look's row has its fold arrow (UPSTREAM.md › Looks).
        let x = crate::panels::hr_look_rows::head(ui, rect, x, l.id.0, sm, index);
        let maskless = index.is_some_and(|i| crate::panels::hr_look_rows::in_look(sm, i));
        let fx_thumb = fc.filter(|_| !maskless).map(|c| c.mask_rect(ui.ctx(), rect, true, 16.0));
        let x = fork_stage_mask_thumb(app, ui, (doc, l, sm), (index.filter(|_| one_list && !maskless), x, rect), fx_thumb, actions);
        let right = crate::hr_gpu_looks::row_tag(ui, rect, right, index.and_then(|i| sm.smart_filters.get(i)).map(|f| f.command.as_str())); // fork(pixel-effects): CPU/GPU tag
        crate::panels::hr_fx_rows::paint_name(ui, rect, x, right, &name, on); // fork(live-effects): shared row painter
        // A filter's name is its own target, apart from the Blending Options icon (#3283): it
        // selects, drags (#4271) and opens the filter's editor on a double-click. The row around
        // it does the same, but only the name carries the row's label and selected state.
        let name_resp = index.map(|i| {
            let name_rect = Rect::from_min_max(pos2(x.min(right), rect.top()), pos2(right, rect.bottom()));
            ui.interact(name_rect, ui.scope_id().with(("sf-name", l.id.0, i)), Sense::click_and_drag())
        });
        match &name_resp {
            Some(r) => r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name)),
            None => resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name)),
        }
        let hit = |f: fn(&egui::Response) -> bool| f(&resp) || name_resp.as_ref().is_some_and(f);
        if hit(egui::Response::drag_started) {
            ui.ctx().data_mut(|d| d.insert_temp::<FilterDrag>(drag_key(), (l.id.0, index)));
        }
        fork_middle_delete(ui.ctx(), doc.id, (l.id.0, index), [Some(&resp), name_resp.as_ref()], actions); // fork
        if hit(egui::Response::clicked) {
            // fork(live-effects): Ctrl-click adds, Shift-click takes a range (UPSTREAM.md › Effect rows in Layers).
            let mods = ui.input(|i| i.modifiers);
            crate::panels::hr_fx_select::click(ui.ctx(), doc.id, l.id.0, index, mods, sm.smart_filters.len());
            crate::panels::hr_look_rows::widen(ui.ctx(), doc.id, l.id.0, &sm.smart_filters); // fork(live-effects): a Look acts whole
            if !active {
                actions.push(("layer.select".into(), json!({"layer": l.id.0})));
            }
            fork_select_effect(l, index, one_list, actions); // fork
        }
        if let Some(i) = index
            && hit(egui::Response::double_clicked)
            && (active || select_before_editor(app, l.id.0, actions))
        {
            fork_open_effect(app, ui.ctx(), (l, sm, i), one_list, actions); // fork
        }
        // fork(layers-panel): the "Effects" row's own fold arrow (UPSTREAM.md › Effect rows line up).
        if let (Some(c), None) = (fc, index) {
            c.fold_arrow(ui, rect, l, folded, actions);
        }
        // fork(live-effects): double-click the "Effects" row folds only the effect rows under it, and again
        // brings them back; the row itself stays (UPSTREAM.md › Effect rows in Layers).
        if index.is_none() && resp.double_clicked() && !eye_resp.hovered() {
            actions.push(("layer.setEffectsExpanded".into(), json!({"layer": l.id.0, "rows": true})));
        }
        // fork(live-effects): right-click menus: an effect's row acts on every selected effect, the "Effects" row on
        // the whole list (UPSTREAM.md › Effect rows in Layers).
        for r in std::iter::once(&resp).chain(name_resp.as_ref()) {
            r.context_menu(|ui| match index {
                Some(i) => crate::panels::hr_fx_menu::row_menu(app, ui, (doc, l, sm), i, one_list, actions),
                None => crate::panels::hr_fx_menu::header_menu(app, ui, (doc, l, sm), folded, actions),
            });
        }
        fork_add_effect_plus(app, ui, l, (rect, cols_right.map(|(_, k)| k.center())), index.is_none() && one_list); // fork(live-effects): the "Effects" row's plus
        if let (Some(i), Some(r)) = (index, blend) {
            let blend_resp = ui.interact(r, ui.scope_id().with(("sf-blend", l.id.0, i)), Sense::click());
            // fork(layers-panel): coloured as effects in the Finder layout (UPSTREAM.md › Effect rows line up).
            let ink = if fc.is_some() { crate::hr_tokens::kind::EFFECT } else { t.icon };
            icons::paint(ui, r, "sliders-horizontal", 13.0, if blend_resp.hovered() { t.text } else { ink });
            let label = crate::i18n::fmt(tl!("Blending Options ({filter})"), &[("filter", &name)]);
            blend_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
            // fork(live-effects): the live Blending Options overlay (UPSTREAM.md › Live Effects)
            if blend_resp.double_clicked()
                && let Err(e) = crate::panels::hr_fx_blend::open(app, ui.ctx(), l.id, i)
            {
                crate::notices::error(app, e);
            }
            blend_resp.on_hover_text(label);
        }
    }
    // Every row of `l` is drawn, so a filter of it selected (now, after this pass's clicks) is on
    // screen: see [`forget_hidden`].
    if ui.ctx().data(|d| d.get_temp::<FilterDrag>(selected_key(doc.id))).is_some_and(|(layer, _)| layer == l.id.0) {
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx().data_mut(|d| d.insert_temp(drawn_key(doc.id), pass));
    }
}

/// fork(live-effects): a middle-click on an effect's row deletes that effect; on the Effects row, all of them
/// (UPSTREAM.md › Delete in Layers deletes only what is selected).
fn fork_middle_delete(
    ctx: &egui::Context,
    doc: photocraft_doc::DocId,
    row: FilterDrag,
    resps: [Option<&egui::Response>; 2],
    actions: &mut Vec<(String, Value)>,
) {
    if resps.into_iter().flatten().any(crate::input::hr_layers_delete::middle_clicked) {
        deselect(ctx, doc);
        actions.push(trash_action(row));
    }
}

/// fork(live-effects, masks): a live effect's own mask, left of its name; a click paints into it (UPSTREAM.md › Live
/// Effects). Returns where the name starts (`x` without a thumbnail).
fn fork_stage_mask_thumb(
    app: &mut PhotocraftApp,
    ui: &mut egui::Ui,
    (doc, l, sm): (&Document, &Layer, &SmartObject),
    (index, x, rect): (Option<usize>, f32, Rect),
    column: Option<Rect>,
    actions: &mut Vec<(String, Value)>,
) -> f32 {
    let Some(i) = index else { return x };
    let t = Tokens::get(ui.ctx());
    let stage = sm.smart_filters.get(i).and_then(photocraft_engine::fx_layer_cmds::stage_id);
    let mask = stage.and_then(|id| l.effects.stage_masks.iter().find(|(m, _)| *m == id).map(|(_, m)| m));
    // fork(layers-panel): in the Finder layout the mask sits in the layer's thumbnail column (`column`) and the
    // name keeps its place (UPSTREAM.md › Effect rows line up).
    let thumb = column.unwrap_or_else(|| crate::mask_thumbs_ui::snap(ui.ctx(), Rect::from_min_size(pos2(x, rect.center().y - 8.0), vec2(16.0, 16.0))));
    if let (Some(stage), Some(mask)) = (stage, mask) {
        // fork(live-effects, masks): drawn, clicked, dragged and right-clicked like every other mask (UPSTREAM.md ›
        // One mask behaviour everywhere).
        let r = crate::hr_mask_kit::MaskRef::Effect { stage, index: i };
        let tex = app.mask_thumb_kind(ui.ctx(), doc, l.id, mask, 100u8.saturating_add((i % 150) as u8));
        let targeted = app.ui.filter_mask_target == Some(l.id.0) && app.filter_mask_targeted() && photocraft_engine::fx_layer_cmds::stage_mask_target(l.id) == Some(stage);
        crate::hr_mask_kit::paint_thumb(ui.painter(), &t, thumb, Some(tex), mask.enabled, targeted);
        let thumb_resp = ui.interact(thumb.expand(2.0), ui.scope_id().with(("fx-stage-mask", l.id.0, i)), Sense::click_and_drag());
        if thumb_resp.clicked() && !ui.input(|i| i.modifiers.any()) {
            crate::panels::hr_fx_select::select(ui.ctx(), doc.id, l.id.0, &[i]); // fork(live-effects)
        }
        fork_mask_thumb_input(app, ui, l, r, &thumb_resp, actions);
        let thumb_resp = thumb_resp.on_hover_text(tl!("Layer mask of this effect: click, then paint black on the canvas to hide the effect there"));
        thumb_resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!("Layer mask of this effect")));
    }
    // fork(live-effects, masks): a mask dragged onto an effect's row goes into that effect's mask.
    if let Some(stage) = stage {
        crate::hr_mask_kit::drop_on(ui.ctx(), ui, l, (crate::hr_mask_kit::MaskRef::Effect { stage, index: i }, true), (rect, rect), actions);
    }
    if column.is_some() { x } else { thumb.right() + 6.0 }
}

/// fork(live-effects): an effect layer's or live stack's "Effects" header is a plain row: every effect has its
/// own mask, so it shows no shared one unless the layer already has it (UPSTREAM.md › Live Effects).
fn fork_header_geometry(sm: &SmartObject, one_list: bool, (header_height, mask_size): (f32, f32)) -> (f32, f32) {
    let effect = photocraft_engine::fx_layer_cmds::is_effect(sm) || sm.is_live();
    // fork(live-effects): one Effects list always shows its overall Effects mask, as small as an effect's own
    // mask (UPSTREAM.md › Live Effects).
    if one_list && mask_size > 0.0 {
        return (SUB_ROW_H, 16.0);
    }
    if (effect || one_list) && sm.filter_mask.is_none() { (SUB_ROW_H, 0.0) } else { (header_height, mask_size) }
}

/// fork(live-effects): a live filter's settings show in Properties (UPSTREAM.md › Live Effects).
fn fork_select_effect(l: &Layer, index: Option<usize>, one_list: bool, actions: &mut Vec<(String, Value)>) {
    match index {
        Some(i) if one_list => actions.push(("ui.hrFilterSelect".into(), json!({"layer": l.id.0, "index": i}))),
        // The "Effects" row shows the whole list (UPSTREAM.md › Adjustments are live effects).
        None if one_list => actions.push(("ui.hrEffectsSelect".into(), json!({"layer": l.id.0}))),
        _ => {}
    }
}

/// fork(live-effects): a live effect's settings open in the overlay (UPSTREAM.md › Live Effects); anything else
/// in its editor, as upstream.
pub(crate) fn fork_open_effect(
    app: &mut PhotocraftApp,
    ctx: &egui::Context,
    (l, sm, i): (&Layer, &SmartObject, usize),
    one_list: bool,
    actions: &mut Vec<(String, Value)>,
) {
    if one_list && crate::panels::hr_fx_props::overlay_fits(sm, i) {
        actions.push(("ui.hrFilterOverlay".into(), json!({"layer": l.id.0, "index": i})));
    } else {
        open_editor(app, ctx, l.id.0, sm, i);
    }
}

/// fork(live-effects): the "Effects" row of live effects has a plus that adds another one.
fn fork_add_effect_plus(app: &mut PhotocraftApp, ui: &mut egui::Ui, l: &Layer, (rect, at): (Rect, Option<egui::Pos2>), shown: bool) {
    if shown {
        let c = at.unwrap_or_else(|| pos2(rect.right() - crate::layer_row_ui::RIGHT_PAD - 9.0, rect.center().y));
        let plus = Rect::from_center_size(c, vec2(18.0, 18.0));
        crate::panels::hr_fx_rows::add_effect_plus(app, ui, l, plus, "fx-live-add");
    }
}

/// fork(live-effects, masks): a click, drag, middle-click or right-click on any mask thumbnail in the Effects rows,
/// the same as on a layer row (UPSTREAM.md › One mask behaviour everywhere).
fn fork_mask_thumb_input(
    app: &PhotocraftApp,
    ui: &egui::Ui,
    l: &Layer,
    r: crate::hr_mask_kit::MaskRef,
    resp: &egui::Response,
    actions: &mut Vec<(String, Value)>,
) {
    use crate::hr_mask_kit as kit;
    if resp.drag_started() && kit::state(l, r).is_some() {
        kit::start_drag(ui.ctx(), l.id, r);
    }
    if resp.clicked() {
        actions.extend(kit::modifier_click(l, r, ui.input(|i| i.modifiers)).unwrap_or_else(|| kit::target(l, r)));
    }
    if crate::input::hr_layers_delete::middle_clicked(resp)
        && let Some(a) = kit::remove(l, r)
    {
        actions.push(a);
    }
    resp.context_menu(|ui| kit::menu(app, ui, l, r, actions));
}

fn filter_row_label(sm: &SmartObject, index: Option<usize>) -> (String, bool, bool) {
    match index {
        // fork(live-effects): effect layers call their stack "Effects".
        None if photocraft_engine::fx_layer_cmds::is_effect(sm) => ("Effects".to_string(), sm.filters_enabled, sm.filters_enabled),
        // fork(live-effects): a layer's live effects are just "Effects" (UPSTREAM.md › Live Effects).
        None => (tl!("Effects").to_string(), sm.filters_enabled, sm.filters_enabled), // fork(live-effects): one name everywhere
        Some(i) => {
            let filter = &sm.smart_filters[i];
            (filter_label(filter), filter.visible && sm.filters_enabled, filter.visible)
        }
    }
}

fn filter_label_x(left: f32, indent: f32, mask_size: f32, index: Option<usize>) -> f32 {
    match index {
        None if mask_size > 0.0 => left + indent + 28.0 + mask_size + 8.0,
        None => left + indent + 28.0,
        Some(_) => left + indent + 60.0,
    }
}

/// What a click on the filter mask thumbnail does: the same as on any mask (target it, ⌥ view it
/// alone, ⇧⌥ as an overlay, ⇧ disable or enable it, ⌘ load it). fork(masks): the rows use
/// `fork_mask_thumb_input` (`hr_mask_kit`); kept for upstream's FILE-215-3 test only.
#[cfg(test)]
fn filter_mask_click(l: &Layer, _sm: &SmartObject, m: egui::Modifiers) -> Vec<(String, Value)> {
    use crate::hr_mask_kit as kit;
    kit::modifier_click(l, kit::MaskRef::Effects, m).unwrap_or_else(|| kit::target(l, kit::MaskRef::Effects))
}

/// Smart filter rows being dragged: the smart object and the filter index (`None` = the Smart
/// Filters row, all of them). Also what a click selects.
pub(crate) type FilterDrag = (u64, Option<usize>);

/// Memory key of the smart filter row being dragged.
pub(crate) fn drag_key() -> egui::Id {
    egui::Id::unique("smart-filter-drag")
}

/// The selected smart filter row of a document.
pub(crate) fn selected_key(doc: photocraft_doc::DocId) -> egui::Id {
    egui::Id::unique(("smart-filter-selected", doc))
}

/// The pass in which the selected smart filter row of a document was last drawn.
fn drawn_key(doc: photocraft_doc::DocId) -> egui::Id {
    egui::Id::unique(("smart-filter-selected-drawn", doc))
}

/// The selected smart filter row, while its smart object is active, the filter still exists and
/// its row is on screen (drawn this pass or the last: the Layers panel may be closed).
pub(crate) fn selected(ctx: &egui::Context, doc: &Document, active: Option<LayerId>) -> Option<FilterDrag> {
    let (layer, filter) = ctx.data(|d| d.get_temp::<FilterDrag>(selected_key(doc.id)))?;
    if active != Some(LayerId(layer)) {
        return None;
    }
    let drawn = ctx.data(|d| d.get_temp::<u64>(drawn_key(doc.id)))?;
    if drawn + 1 < ctx.cumulative_pass_nr() {
        return None;
    }
    let sm = doc.layer(LayerId(layer))?.filter_stack()?; // fork(live-effects): live filters
    let exists = match filter {
        Some(i) => i < sm.smart_filters.len(),
        None => !sm.smart_filters.is_empty(),
    };
    exists.then_some((layer, filter))
}

/// Forgets the selected smart filter row: its smart object's own row was clicked, or the filter
/// was deleted (its index would now name the next one).
pub(crate) fn deselect(ctx: &egui::Context, doc: photocraft_doc::DocId) {
    ctx.data_mut(|d| d.remove::<FilterDrag>(selected_key(doc)));
}

/// Forgets the selected smart filter row when the Layers panel didn't draw it this pass (its smart
/// object is in a closed group, filtered out or isolated away): Delete must never remove a filter
/// nobody sees highlighted.
pub(crate) fn forget_hidden(ctx: &egui::Context, doc: photocraft_doc::DocId) {
    let picked = ctx.data(|d| d.get_temp::<FilterDrag>(selected_key(doc)));
    let drawn = ctx.data(|d| d.get_temp::<u64>(drawn_key(doc)));
    if picked.is_some() && drawn != Some(ctx.cumulative_pass_nr()) {
        deselect(ctx, doc);
    }
}

/// While smart filters are dragged: their name by the pointer, and the copy cursor while ⌥ is held.
pub(crate) fn drag_feedback(ctx: &egui::Context, doc: &Document) {
    let Some((from, filter)) = ctx.data(|d| d.get_temp::<FilterDrag>(drag_key())) else { return };
    let Some(p) = ctx.input(|i| i.pointer.interact_pos()) else { return };
    let label = match (filter, doc.layer(LayerId(from)).and_then(|l| l.filter_stack())) {
        (Some(i), Some(sm)) => sm.smart_filters.get(i).map_or_else(String::new, filter_label),
        _ => "Effects".to_string(), // fork(live-effects): one Effects list
    };
    crate::layer_transfer::ghost(ctx, p, &label);
    // fork(live-effects, vector-effects): a vector effect (Roughen…) only lands on Vector layers and their shapes (UPSTREAM.md ›
    // Effects work the same everywhere).
    let vector = filter.and_then(|i| doc.layer(LayerId(from))?.filter_stack()?.smart_filters.get(i).map(|f| photocraft_doc::is_vector_stage(&f.command)));
    ctx.data_mut(|d| d.insert_temp(vector_drag_key(), vector.unwrap_or(false)));
    if ctx.input(|i| i.modifiers.alt) {
        ctx.set_cursor_icon(egui::CursorIcon::Copy);
    }
}

/// The command for dropping the smart filters of `from` on the smart object `target`: they move
/// there, or with ⌥ held on release are copied (Photoshop).
pub(crate) fn drop_action(from: u64, filter: Option<usize>, target: LayerId, copy: bool) -> (String, Value) {
    let mut payload = json!({"from": from, "to": target.0, "copy": copy});
    if let (Some(i), Some(o)) = (filter, payload.as_object_mut()) {
        o.insert("filter".into(), json!(i));
    }
    // fork(live-effects): one Effects list on every layer: effects move with their own masks, onto any layer
    // that takes effects (UPSTREAM.md › Live Effects › Drag effects between layers).
    ("layer.liveEffects.transfer".into(), payload)
}

/// fork(live-effects): whether `l` accepts effects dragged from another layer: any layer with an Effects list.
fn takes_dropped_effects(l: &Layer) -> bool {
    photocraft_engine::fx_layer_cmds::takes_effect_stack(l) && !l.locks.all
}

fn vector_drag_key() -> egui::Id {
    egui::Id::unique("hr-fx-drag-vector")
}

/// fork(live-effects, vector-effects): whether the effect being dragged can land on `l`: a vector effect (Roughen…) only on a
/// Vector layer or a drawn shape (UPSTREAM.md › Effects work the same everywhere). A refused drop
/// still goes to the engine, which says why in the status bar.
fn lands_on(ctx: &egui::Context, l: &Layer) -> bool {
    let vector = ctx.data(|d| d.get_temp::<bool>(vector_drag_key())).unwrap_or(false);
    !vector || (photocraft_engine::hr_vector_layer::is_vector_kind(l) && !photocraft_engine::cmd::hr_vector_fx::is_generated(l))
}

/// fork(live-effects): effects from another layer dragged over a row of `l`'s Effects list: a line marks where
/// they land (above or below that row; the Effects row: on top), the release moves them there, or
/// copies them with ⌥ (UPSTREAM.md › Live Effects › Drag effects between layers).
fn cross_drop(ui: &egui::Ui, doc: &Document, l: &Layer, n: usize, row: Option<usize>, rect: Rect) -> Vec<(String, Value)> {
    cross_drop_one(ui, doc, l, n, row, rect).unwrap_or_default()
}

fn cross_drop_one(ui: &egui::Ui, doc: &Document, l: &Layer, n: usize, row: Option<usize>, rect: Rect) -> Option<Vec<(String, Value)>> {
    let ctx = ui.ctx();
    let (from, filter) = ctx.data(|d| d.get_temp::<FilterDrag>(drag_key()))?;
    let p = ctx.input(|i| i.pointer.interact_pos())?;
    if from == l.id.0 || !rect.contains(p) || !takes_dropped_effects(l) || !lands_on(ctx, l) {
        return None;
    }
    let above = p.y < rect.center().y;
    let at = match row {
        None => n,
        Some(i) if above => i + 1,
        Some(i) => i,
    };
    let t = Tokens::get(ctx);
    let y = if above && row.is_some() { rect.top() } else { rect.bottom() };
    ui.painter().line_segment([pos2(rect.left() + 30.0, y), pos2(rect.right(), y)], Stroke::new(2.0, t.accent));
    if !ctx.input(|i| i.pointer.any_released()) {
        return None;
    }
    let copy = ctx.input(|i| i.modifiers.alt);
    // fork(live-effects): several selected effects go together (UPSTREAM.md › Effect rows in Layers).
    if let Some(rows) = filter.and_then(|i| crate::panels::hr_fx_select::dragged_rows(ctx, doc, from, i)) {
        return Some(crate::panels::hr_fx_select::transfer(ctx, from, &rows, l.id.0, Some(at), copy));
    }
    let (id, mut payload) = drop_action(from, filter, l.id, copy);
    if let Some(o) = payload.as_object_mut() {
        o.insert("at".into(), json!(at));
    }
    Some(vec![(id, payload)])
}

/// Another layer's row accepts the effects being dragged: outlined while the pointer is over it,
/// dropped on release (fork(live-effects): any layer that takes effects, not only smart objects).
pub(crate) fn drop_on_row(ctx: &egui::Context, ui: &egui::Ui, doc: &Document, l: &Layer, rect: Rect, actions: &mut Vec<(String, Value)>) {
    let Some((from, filter)) = ctx.data(|d| d.get_temp::<FilterDrag>(drag_key())) else { return };
    let Some(p) = ctx.input(|i| i.pointer.interact_pos()) else { return };
    // fork(live-effects): every layer that takes effects accepts them, not only smart objects.
    if from == l.id.0 || !takes_dropped_effects(l) || !rect.contains(p) {
        return;
    }
    if lands_on(ctx, l) {
        let t = Tokens::get(ctx);
        ui.painter().rect_stroke(rect.shrink(1.0), t.radius_sm, Stroke::new(2.0, t.accent), StrokeKind::Inside);
    }
    if ctx.input(|i| i.pointer.any_released()) {
        let copy = ctx.input(|i| i.modifiers.alt);
        // fork(live-effects): several selected effects go together (UPSTREAM.md › Effect rows in Layers).
        match filter.and_then(|i| crate::panels::hr_fx_select::dragged_rows(ctx, doc, from, i)) {
            Some(rows) => actions.extend(crate::panels::hr_fx_select::transfer(ctx, from, &rows, l.id.0, None, copy)),
            None => actions.push(drop_action(from, filter, l.id, copy)),
        }
    }
}

/// Where `layer.smartFilter.move` puts filter `src` (stack index, 0 = bottom) dropped on the row
/// of filter `row` (`None`: the Smart Filters row, i.e. on top of the stack), `above` or below
/// it, in a stack of `n`. `None` when the filter would stay where it is.
fn reorder_target(src: usize, row: Option<usize>, above: bool, n: usize) -> Option<usize> {
    let to = match row {
        None => n.checked_sub(1)?,
        Some(i) if i == src => return None,
        // Above a row is just over it in the stack, below a row just under it. `move` removes
        // the filter first, so the filters over `src` shift down by one.
        Some(i) if above => {
            if src < i {
                i
            } else {
                i + 1
            }
        }
        Some(i) => {
            if src < i {
                i - 1
            } else {
                i
            }
        }
    };
    (to < n && to != src).then_some(to)
}

/// A filter dragged up or down its own smart object's stack (Photoshop): over another row of the
/// stack a line marks where it lands, above or below that row (the Smart Filters row: on top),
/// and the release moves it there. The bottom filter is applied first, so the order changes the
/// result (Unsharp Mask over a blur sharpens the blurred image; under it, the sharpening is
/// blurred). Returns the filter's new index and the command.
fn reorder_drop(ui: &egui::Ui, doc: photocraft_doc::DocId, l: &Layer, n: usize, row: Option<usize>, rect: Rect) -> Option<(Vec<usize>, Vec<(String, Value)>)> {
    let ctx = ui.ctx();
    let (from, src) = ctx.data(|d| d.get_temp::<FilterDrag>(drag_key()))?;
    let (src, p) = (src?, ctx.input(|i| i.pointer.interact_pos())?);
    // Only the part of the row the list shows: one half scrolled under the panel's header takes
    // no drop there (#13118, as masks since #10485).
    if from != l.id.0 || !rect.intersect(ui.clip_rect()).contains(p) {
        return None;
    }
    let above = p.y < rect.center().y;
    // fork(live-effects): several selected effects move together (UPSTREAM.md › Effect rows in Layers).
    let rows = crate::panels::hr_fx_select::indices(ctx, doc, from, n);
    if rows.len() > 1 && rows.contains(&src) {
        let slot = match row {
            None => n,
            Some(i) if above => i + 1,
            Some(i) => i,
        };
        if row.is_some_and(|i| rows.contains(&i)) {
            return None;
        }
        let t = Tokens::get(ctx);
        let y = if above && row.is_some() { rect.top() } else { rect.bottom() };
        ui.painter().line_segment([pos2(rect.left() + 30.0, y), pos2(rect.right(), y)], Stroke::new(2.0, t.accent));
        if !ctx.input(|i| i.pointer.any_released()) {
            return None;
        }
        let (acts, at) = crate::panels::hr_fx_select::drop_rows(ctx, from, &rows, n, slot);
        return Some((at, acts));
    }
    let to = reorder_target(src, row, above, n)?;
    let t = Tokens::get(ctx);
    let y = if above && row.is_some() { rect.top() } else { rect.bottom() };
    ui.painter().line_segment([pos2(rect.left() + 30.0, y), pos2(rect.right(), y)], Stroke::new(2.0, t.accent));
    ctx.input(|i| i.pointer.any_released()).then(|| (vec![to], vec![("layer.smartFilter.move".into(), json!({"layer": l.id.0, "index": src, "to": to}))]))
}

/// Smart filters dropped on the footer's Delete button: a filter's row deletes that filter, the
/// Smart Filters row clears them all.
pub(crate) fn trash_action((layer, filter): FilterDrag) -> (String, Value) {
    match filter {
        Some(i) => ("layer.smartFilter.delete".into(), json!({"layer": layer, "index": i})),
        None => ("layer.smartFilter.clearSmartFilters".into(), json!({"layer": layer})),
    }
}

/// Delete or Backspace with no modifiers while a filter's row is selected removes that filter (the
/// Smart Filters row: all of them), as the panel's Delete button does (#4751), instead of
/// deleting the smart object or reaching Edit › Clear.
pub(crate) fn keys(app: &mut PhotocraftApp, ctx: &egui::Context) -> bool {
    use crate::shortcut_dispatch::Focus;
    // Text fields and widgets that delete with these keys themselves keep them (#1534).
    if app.ui.text_edit.is_some() || matches!(Focus::of(ctx), Focus::Text | Focus::DeletingWidget) {
        return false;
    }
    let Some(st) = app.session.active() else { return false };
    let Some(picked) = selected(ctx, &st.doc, st.active_layer) else { return false };
    let doc = st.doc.id;
    // fork(live-effects): Ctrl+D duplicates the selected effects while an effect row was the last thing clicked;
    // otherwise it stays Deselect (UPSTREAM.md › Effect rows in Layers).
    let armed = crate::panels::hr_fx_select::armed(ctx);
    if let (true, (layer, Some(_))) = (armed, picked)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::D))
    {
        let filters = st.doc.layer(LayerId(layer)).and_then(Layer::filter_stack).map(|sm| sm.smart_filters.clone()).unwrap_or_default();
        let rows = crate::panels::hr_fx_select::indices(ctx, doc, layer, filters.len());
        // fork(live-effects): a selected Look duplicates with its effects (UPSTREAM.md › Looks).
        let (acts, copies) = crate::panels::hr_look_rows::duplicate(ctx, layer, &filters, &rows).unwrap_or_else(|| crate::panels::hr_fx_select::duplicate(ctx, layer, &rows));
        run_all(app, acts);
        crate::panels::hr_fx_select::select(ctx, doc, layer, &copies);
        return true;
    }
    // fork(live-effects): Ctrl+G groups the selected effects as a Look (UPSTREAM.md › Looks).
    if let (true, (layer, Some(_))) = (armed, picked) {
        let doc_now = st.doc.clone();
        if crate::panels::hr_look_rows::group_key(app, ctx, &doc_now, layer) {
            return true;
        }
    }
    let Some(st) = app.session.active() else { return false };
    // Only where the key would delete the smart object: Quick Mask, a single channel, a targeted
    // mask or a selection keep their own Delete.
    if crate::shortcut_dispatch::delete_key_command(app, "edit.clear".into()) != "layer.delete" {
        return false;
    }
    let mods = ctx.input(|i| i.modifiers);
    if !mods.is_none() || !ctx.input_mut(|i| i.consume_key(mods, egui::Key::Delete) || i.consume_key(mods, egui::Key::Backspace)) {
        return false;
    }
    // fork(live-effects): Delete removes every selected effect (UPSTREAM.md › Effect rows in Layers).
    let acts = multi_trash(ctx, &st.doc, picked);
    deselect(ctx, doc);
    run_all(app, acts);
    true
}

/// fork(live-effects): what Delete removes: every selected effect of the picked row's layer, else
/// [`trash_action`] (UPSTREAM.md › Effect rows in Layers).
pub(crate) fn multi_trash(ctx: &egui::Context, doc: &Document, picked: FilterDrag) -> Vec<(String, Value)> {
    let (layer, index) = picked;
    let n = doc.layer(LayerId(layer)).and_then(Layer::filter_stack).map_or(0, |sm| sm.smart_filters.len());
    let rows = crate::panels::hr_fx_select::indices(ctx, doc.id, layer, n);
    if index.is_some() && rows.len() > 1 {
        return crate::panels::hr_fx_select::delete(ctx, layer, &rows);
    }
    vec![trash_action(picked)]
}

/// fork(live-effects): runs `acts` in order, stopping at the first error (shown in the status bar).
pub(crate) fn run_all(app: &mut PhotocraftApp, acts: Vec<(String, Value)>) {
    for (command, params) in acts {
        if let Err(e) = app.run(&command, params) {
            app.ui.status = e;
            app.ui.status_error = true;
            return;
        }
    }
}

/// Re-opens a smart filter's dialog with its recorded parameters; OK runs
/// `layer.smartFilter.setParams` instead of adding another filter (see `dialogs::confirm`).
pub fn open_editor(app: &mut PhotocraftApp, ctx: &egui::Context, layer: u64, sm: &SmartObject, index: usize) {
    let Some(f) = sm.smart_filters.get(index) else { return };
    // fork(live-effects): a layer effect stage is edited in Properties (UPSTREAM.md › Live Effects).
    if f.command == photocraft_engine::fx_layer_cmds::STYLE_STAGE {
        return;
    }
    // Camera Raw has its own full-window dialog rather than a generic parameter form.
    if f.command == photocraft_engine::lens_cmds::RAW {
        if let Err(e) = crate::camera_raw_ui::open_smart_filter(app, ctx, photocraft_doc::LayerId(layer), index) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        return;
    }
    // So has the Filter Gallery.
    if f.command == "filter.filterGallery" {
        if let Err(e) = crate::gallery_ui::open_smart_filter(app, photocraft_doc::LayerId(layer), index) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        return;
    }
    // And Liquify, which re-opens with the filter's recorded strokes.
    if f.command == photocraft_engine::distort_cmds::LIQUIFY {
        if let Err(e) = crate::liquify_ui::open_smart_filter(app, ctx, photocraft_doc::LayerId(layer), index) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        return;
    }
    // fork(pixel-effects): and Adaptive Wide Angle, with its constraints (UPSTREAM.md › Effect fixes from the 2026-12-15 rating).
    if f.command == "filter.adaptiveWideAngle" {
        if let Err(e) = crate::wide_angle_ui::open_smart_filter(app, ctx, photocraft_doc::LayerId(layer), index) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        return;
    }
    let target = match crate::smart_filter_dialog::target(app, photocraft_doc::LayerId(layer), index) {
        Ok(target) => target,
        Err(e) => {
            crate::notices::error(app, e);
            return;
        }
    };
    let Some(id) = crate::adjust_dialog::open_smart_filter(app, &f.command, &f.params, target.clone()).or_else(|| {
        let id = crate::filter_dialog::has_dialog(&f.command).then(|| crate::filter_dialog::open(app, &f.command)).flatten()?;
        // The filter dialog opens on the user's last-used values; a recorded filter that lacks a
        // key must show (and save) the schema default instead.
        let mut fields = app.ui.dialog_mut(id)?.fields.clone();
        crate::filter_dialog::reset_fields(app, &mut fields);
        if let Value::Object(p) = &f.params {
            fields.extend(p.iter().filter(|(key, _)| !key.starts_with("__")).map(|(key, value)| (key.clone(), value.clone())));
        }
        app.ui.dialog_mut(id)?.fields = fields;
        Some(id)
    }) else {
        return;
    };
    if let Some(d) = app.ui.dialog_mut(id) {
        d.fields.insert("__smartFilter".into(), target);
    }
}

/// The command a filter dialog's live preview runs ([`confirm_command`]'s): the Smart Filter blending
/// command for its Blending Options dialog, `layer.smartFilter.setParams` while it edits a smart filter
/// (#6324), else `command`.
pub fn preview_command<'a>(fields: &serde_json::Map<String, Value>, command: &'a str) -> &'a str {
    if crate::smart_filter_dialog::owns(fields) {
        crate::smart_filter_dialog::COMMAND
    } else if fields.contains_key("__smartFilter") {
        "layer.smartFilter.setParams"
    } else {
        command
    }
}

/// The command a confirmed filter dialog runs: smart-filter edits update the recorded filter.
pub fn confirm_command(app: &PhotocraftApp, fields: &serde_json::Map<String, Value>, command: String, params: Value) -> Result<(String, Value), String> {
    // One builder for the preview and for OK, so the two cannot differ.
    if fields.contains_key("__smartFilter") {
        return crate::smart_filter_dialog::edit_command(app, fields);
    }
    Ok((command, params))
}

#[cfg(test)]
mod editor_tests;

#[cfg(test)]
mod layer_thumbnail_scaling_tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    #[ignore = "fork(upstream-fixes): checks upstream UI that Photo replaced or changed on purpose (2026-12-06 audit, UPSTREAM.md › Tests)"]
    fn sub_rows_stay_compact_while_the_smart_filter_mask_follows_thumbnail_setting() {
        for setting in [LayerThumbnailSize::None, LayerThumbnailSize::Small, LayerThumbnailSize::Medium, LayerThumbnailSize::Large] {
            let mut session = photocraft_engine::Session::new();
            session.execute("file.new", json!({"width": 50, "height": 38})).unwrap();
            session.execute("edit.fill", json!({"color": "#8A42B3"})).unwrap();
            session.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap();
            session.execute("filter.blur.gaussianBlur", json!({"radius": 3})).unwrap();
            session.execute("filter.sharpen.unsharpMask", json!({"amount": 80, "radius": 1, "threshold": 0})).unwrap();
            session.execute("layer.layerStyle.dropShadow", json!({"size": 2})).unwrap();
            assert!(matches!(session.active().unwrap().doc.layers.last().unwrap().content, LayerContent::Smart(_)));
            let mut h = Harness::builder().with_size(vec2(1440.0, 1400.0)).with_max_steps(64).build_eframe(move |cc| {
                PhotocraftApp::setup_context(&cc.egui_ctx, Default::default());
                PhotocraftApp::new(session, crate::Services::default())
            });
            h.state_mut().ui.layers_panel_options.thumbnail_size = setting;
            h.run_steps(8);
            // Filter and effect rows keep Photoshop's compact height at every thumbnail size.
            for label in ["Gaussian Blur", "Unsharp Mask", "Effects", "Drop Shadow"] {
                let rect = h.get_by_label(label).rect();
                assert!((rect.height() - SUB_ROW_H).abs() < 1.0, "{setting:?}: {label} was {rect:?}, expected {SUB_ROW_H}");
            }
            // Only the Smart Filters header grows, just enough for its shared-mask thumbnail.
            let (header, mask) = smart_filters_header_geometry(setting, true);
            let rect = h.get_by_label("Smart Filters").rect();
            assert!((rect.height() - header).abs() < 1.0, "{setting:?}: Smart Filters was {rect:?}, expected {header}");
            assert!(mask <= header - 6.0 || mask == 0.0, "{setting:?}: a {mask} mask must fit a {header} row");
            assert_eq!(mask == 0.0, setting == LayerThumbnailSize::None, "{setting:?}: the mask hides only at None");
            if let Some(dir) = std::env::var_os("PHOTOCRAFT_LAYERS_SNAPSHOTS") {
                let dir = std::path::PathBuf::from(dir);
                std::fs::create_dir_all(&dir).unwrap();
                h.render().unwrap().save(dir.join(format!("layers-sub-rows-{setting:?}.png"))).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use photocraft_engine::Session;

    use super::*;
    use crate::Services;

    fn smart(app: &PhotocraftApp) -> (photocraft_doc::Layer, photocraft_doc::SmartObject) {
        let st = app.session.active().unwrap();
        let l = st.doc.layer(st.active_layer.unwrap()).unwrap().clone();
        let LayerContent::Smart(sm) = l.content.clone() else { panic!("not a smart object") };
        (l, sm)
    }

    /// FILE-215-3: clicking the filter mask thumbnail targets it, the Brush paints into it (not
    /// the layer mask, no rasterize prompt), and clicking the layer thumbnail goes back.
    #[test]
    fn the_filter_mask_thumbnail_targets_the_filter_mask() {
        let mut app = PhotocraftApp::new(Session::new(), Services::default());
        app.run("file.new", json!({"width": 32, "height": 32})).unwrap();
        app.run("layer.new.layer", json!({})).unwrap();
        app.run("edit.fill", json!({"contents": "color", "color": "#ff0000"})).unwrap();
        app.run("layer.smartObjects.convertToSmartObject", json!({})).unwrap();
        app.run("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
        let (l, sm) = smart(&app);
        let actions = super::filter_mask_click(&l, &sm, egui::Modifiers::NONE);
        assert_eq!(actions.last().unwrap().0, "ui.filterMaskTarget");
        assert!(super::filter_mask_click(&l, &sm, egui::Modifiers::ALT).is_empty(), "nothing to view yet");
        app.ui.filter_mask_target = Some(l.id.0);
        app.sync_views();
        assert!(app.filter_mask_targeted());
        assert_eq!(crate::canvas::paint_target(&app), json!("filterMask"));
        // fork(live-effects): a filter adds a new effect, it doesn't filter the mask (UPSTREAM.md › Live Effects).
        assert!(app.with_mask_target("filter.blur.gaussianBlur", json!({})).get("target").is_none());
        assert!(crate::rasterize_prompt::needed(&app).is_none(), "painting the filter mask needs no rasterizing");
        app.run(
            "paint.stroke",
            json!({"points": [[4, 0], [4, 31]], "size": 4, "hardness": 1, "color": "#000000", "target": crate::canvas::paint_target(&app)}),
        )
        .unwrap();
        let (l, sm) = smart(&app);
        assert_eq!(sm.filter_mask.as_ref().unwrap().value(4, 16), 0.0);
        assert!(l.mask.is_none(), "no layer mask");
        assert_eq!(super::filter_mask_click(&l, &sm, egui::Modifiers::ALT).last().unwrap().1["mask"], "filter");
        // Targeting a layer mask (or the pixels, `ui.maskTarget`) ends it.
        app.ui.mask_target = true;
        app.sync_views();
        assert_eq!(app.ui.filter_mask_target, None, "a layer mask target replaces it");
    }

    #[test]
    fn selecting_the_filter_mask_replaces_a_layer_mask_view() {
        let mut app = PhotocraftApp::new(Session::new(), Services::default());
        app.run("file.new", json!({"width": 32, "height": 32})).unwrap();
        app.run("layer.new.layer", json!({})).unwrap();
        app.run("edit.fill", json!({"contents": "color", "color": "#ff0000"})).unwrap();
        app.run("layer.smartObjects.convertToSmartObject", json!({})).unwrap();
        app.run("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
        app.run("layer.layerMask.revealAll", json!({})).unwrap();
        app.run("view.layerMask", json!({"mode": "gray"})).unwrap();
        app.sync_mask_targets();
        assert!(app.layer_mask_targeted());
        let id = app.session.active().unwrap().active_layer.unwrap();
        app.select_filter_mask_target(Some(id.0));
        app.sync_views();
        assert!(app.filter_mask_targeted());
        assert!(!app.layer_mask_targeted());
        assert!(photocraft_engine::mask_view_cmds::current(app.session.active().unwrap()).is_none());
        app.run("paint.stroke", json!({"points": [[8, 8]], "size": 6, "hardness": 1, "color": "#000000"})).unwrap();
        let st = app.session.active().unwrap();
        let layer = st.doc.layer(id).unwrap();
        assert_eq!(layer.mask.as_ref().unwrap().value(8, 8), 1.0);
        let LayerContent::Smart(sm) = &layer.content else { panic!("smart object") };
        assert_eq!(sm.filter_mask.as_ref().unwrap().value(8, 8), 0.0);
        app.run("view.layerMask", json!({"mode": "gray", "mask": "filter"})).unwrap();
        app.select_filter_mask_target(Some(id.0));
        assert!(photocraft_engine::mask_view_cmds::current(app.session.active().unwrap()).unwrap().filter, "a matching filter-mask view stays open");
    }

    /// A pixel layer, a shape layer and a smart object, in that order.
    fn layers() -> [Layer; 3] {
        let mut s = photocraft_engine::Session::new();
        s.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
        // An empty layer can't become a smart object: fill it first.
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#336699"})).unwrap();
        let smart = s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap()["layer"].as_u64().unwrap();
        let shape = s.execute("shape.create", json!({"kind": "rect", "rect": [8, 8, 40, 24], "fill": "#cc3333"})).unwrap()["layer"].as_u64().unwrap();
        let pixel = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        let doc = &s.active().unwrap().doc;
        [pixel, shape, smart].map(|id| doc.layer(photocraft_doc::LayerId(id)).unwrap().clone())
    }

    /// Stack [A, B, C] (A at the bottom, drawn last): where a dragged filter lands.
    #[test]
    fn a_filter_dropped_above_or_below_a_row_lands_next_to_it() {
        // A over C: [B, C, A]. A under C: [B, A, C].
        assert_eq!(reorder_target(0, Some(2), true, 3), Some(2));
        assert_eq!(reorder_target(0, Some(2), false, 3), Some(1));
        // C under A: [C, A, B]. C over A: [A, C, B].
        assert_eq!(reorder_target(2, Some(0), false, 3), Some(0));
        assert_eq!(reorder_target(2, Some(0), true, 3), Some(1));
        // The Smart Filters row: on top.
        assert_eq!(reorder_target(0, None, false, 3), Some(2));
        // Next to where it already is, or on itself: nothing to do.
        assert_eq!(reorder_target(1, Some(2), false, 3), None);
        assert_eq!(reorder_target(1, Some(0), true, 3), None);
        assert_eq!(reorder_target(1, Some(1), true, 3), None);
        assert_eq!(reorder_target(2, None, true, 3), None);
        assert_eq!(reorder_target(0, None, true, 0), None);
    }

    #[test]
    fn shape_layers_and_smart_objects_carry_a_thumbnail_badge() {
        let [pixel, shape, smart] = layers();
        assert_eq!(thumb_badge_kind(&pixel), None);
        assert_eq!(thumb_badge_kind(&shape), Some(ThumbBadge::Shape), "#4584");
        assert_eq!(thumb_badge_kind(&smart), Some(ThumbBadge::Smart));
    }

    /// The rects `thumb_badge` fills for `l` over `thumb`, with their colours.
    fn filled(l: &Layer, thumb: Rect) -> Vec<(Rect, Color32)> {
        let l = l.clone();
        let mut h = egui_kittest::Harness::new_ui(move |ui| thumb_badge(ui, &l, thumb));
        h.run();
        let badge = thumb_badge_rect(thumb).expand(0.5);
        let rects = h.output().shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Rect(r) if badge.contains_rect(r.rect) && r.fill != Color32::TRANSPARENT => Some((r.rect, r.fill)),
            _ => None,
        });
        rects.collect()
    }

    /// #4584: a shape layer's thumbnail shows a path with four anchor points in its corner.
    #[test]
    #[ignore = "fork(upstream-fixes): checks upstream UI that Photo replaced or changed on purpose (2026-12-06 audit, UPSTREAM.md › Tests)"]
    fn shape_badge_paints_a_path_with_an_anchor_on_each_corner() {
        let [pixel, shape, smart] = layers();
        let thumb = Rect::from_min_size(pos2(20.0, 20.0), vec2(34.0, 34.0));
        let t = Tokens::get(&egui::Context::default());
        let frame = thumb_badge_rect(thumb);
        assert!(frame.right() > thumb.right() && frame.bottom() > thumb.bottom(), "over the bottom-right corner");
        assert!(filled(&pixel, thumb).is_empty(), "a pixel layer has no badge");

        let drawn = filled(&shape, thumb);
        assert!(drawn.contains(&(frame, t.field)), "the badge's frame");
        let anchors: Vec<Rect> = drawn.iter().filter(|(_, c)| *c == t.icon).map(|(r, _)| *r).collect();
        let path = frame.shrink(SHAPE_PATH_INSET);
        let corners = [path.left_top(), path.right_top(), path.right_bottom(), path.left_bottom()];
        assert_eq!(anchors.iter().map(Rect::center).collect::<Vec<_>>(), corners);
        for a in &anchors {
            assert_eq!(a.size(), vec2(SHAPE_ANCHOR, SHAPE_ANCHOR));
            assert!(frame.shrink(1.0).contains_rect(*a), "inside the frame's border");
        }

        // The smart-object badge keeps its frame and draws no anchors.
        let drawn = filled(&smart, thumb);
        assert!(drawn.contains(&(frame, t.field)));
        assert!(drawn.iter().all(|(_, c)| *c != t.icon));
    }

    /// #5689: an Image › Adjustments recorded on a smart object (Brightness/Contrast…) opens its
    /// own editor from the Smart Filters row, with the recorded settings, and OK updates that
    /// filter instead of stacking another.
    #[test]
    fn an_adjustment_smart_filter_opens_its_editor_and_updates_it() {
        let mut s = photocraft_engine::Session::new();
        s.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("edit.fill", json!({"contents": "black"})).unwrap();
        let id = s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("image.adjustments.brightnessContrast", json!({"brightness": 40, "contrast": -10})).unwrap();
        let mut app = PhotocraftApp::new(s, crate::Services::default());
        let sm = match &app.session.active().unwrap().doc.layer(photocraft_doc::LayerId(id)).unwrap().content {
            LayerContent::Smart(sm) => sm.clone(),
            other => panic!("expected a smart object, got {other:?}"),
        };
        assert_eq!(sm.smart_filters.len(), 1);
        open_editor(&mut app, &egui::Context::default(), id, &sm, 0);
        let d = app.ui.dialogs.last().expect("the adjustment editor opened");
        assert_eq!(d.fields.get("__adjust").and_then(Value::as_str), Some("brightnessContrast"));
        assert_eq!(d.fields.get("brightness").and_then(Value::as_f64), Some(40.0), "the recorded settings");
        assert_eq!(d.fields.get("contrast").and_then(Value::as_f64), Some(-10.0));
        let dialog = d.id;
        // OK updates the recorded filter (one history step), it does not add a second filter.
        crate::dialogs::confirm(&mut app, dialog).unwrap();
        let LayerContent::Smart(sm) = &app.session.active().unwrap().doc.layer(photocraft_doc::LayerId(id)).unwrap().content else {
            panic!("the layer stays a smart object");
        };
        assert_eq!(sm.smart_filters.len(), 1, "no filter was stacked");
        assert_eq!(sm.smart_filters[0].params.get("brightness").and_then(Value::as_f64), Some(40.0));
        assert_eq!(sm.smart_filters[0].params.get("contrast").and_then(Value::as_f64), Some(-10.0));
    }

    /// #11463: a Selective Color smart filter recorded in the single-colour form, re-edited. Its
    /// old `cyan` and `relative` must not survive replacement and override the edit when the filter
    /// renders and reopens.
    #[test]
    fn a_selective_color_smart_filter_in_the_old_form_keeps_its_edit() {
        let mut s = photocraft_engine::Session::new();
        s.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#2030c0"})).unwrap();
        let id = s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("image.adjustments.selectiveColor", json!({"colors": "blues", "cyan": 30, "relative": false})).unwrap();
        let mut app = PhotocraftApp::new(s, crate::Services::default());
        app.background_jobs = false;
        let recorded = |app: &PhotocraftApp| match &app.session.active().unwrap().doc.layer(photocraft_doc::LayerId(id)).unwrap().content {
            LayerContent::Smart(sm) => sm.clone(),
            other => panic!("expected a smart object, got {other:?}"),
        };
        let sm = recorded(&app);
        assert_eq!(sm.smart_filters[0].params.get("cyan").and_then(Value::as_f64), Some(30.0), "recorded in the old form");
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_ui_state(|ui, app| crate::dialogs::show(app, ui.ctx()), app);
        PhotocraftApp::setup_context(&h.ctx, crate::theme::ThemeKind::ALL[0]);
        let ctx = h.ctx.clone();
        open_editor(h.state_mut(), &ctx, id, &sm, 0);
        let dialog = h.state().ui.dialogs.last().unwrap().id;
        h.run_steps(3);
        let fields = &h.state_mut().ui.dialog_mut(dialog).unwrap().fields;
        assert!(!fields.contains_key("cyan") && !fields.contains_key("relative"), "folded: {fields:?}");
        assert_eq!(fields["colors"], json!("blues"), "normalization keeps the selected colour");
        assert_eq!(fields["blues"][0].as_f64(), Some(30.0));
        assert_eq!(fields["method"], json!("absolute"));
        // Edit the row and the Method, then OK.
        let fields = &mut h.state_mut().ui.dialog_mut(dialog).unwrap().fields;
        fields.insert("blues".into(), json!([10.0, 0.0, 0.0, 0.0]));
        fields.insert("method".into(), json!("relative"));
        h.run_steps(2);
        crate::dialogs::confirm(h.state_mut(), dialog).unwrap();
        let sm = recorded(h.state());
        assert_eq!(sm.smart_filters.len(), 1, "no filter was stacked");
        let photocraft_doc::Adjustment::SelectiveColor { relative, adjustments } =
            photocraft_engine::adjust_cmds::selective_from_params(&sm.smart_filters[0].params, None).unwrap()
        else {
            panic!("Selective Color params");
        };
        assert!(relative, "the edited Method renders");
        assert_eq!(adjustments[4], [10.0, 0.0, 0.0, 0.0], "the edited row renders");
        // And reopens as edited.
        open_editor(h.state_mut(), &ctx, id, &sm, 0);
        let dialog = h.state().ui.dialogs.last().unwrap().id;
        h.run_steps(3);
        let fields = &h.state_mut().ui.dialog_mut(dialog).unwrap().fields;
        assert_eq!(fields["colors"], json!("blues"), "reopening keeps the selected colour");
        assert_eq!(fields["blues"][0].as_f64(), Some(10.0));
        assert_eq!(fields["method"], json!("relative"));
    }

    /// #6324: a smart filter opened for editing previews, and its preview replaces the filter in
    /// the stack (as OK does) instead of stacking a second one.
    #[test]
    fn an_edited_smart_filter_previews_what_ok_gives() {
        let mut s = photocraft_engine::Session::new();
        s.execute("file.new", json!({"width": 64, "height": 48, "background": "#ffffff"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("select.all", json!({})).unwrap();
        s.execute("edit.stroke", json!({"width": 4, "color": "#000000", "location": "inside"})).unwrap();
        s.execute("select.deselect", json!({})).unwrap();
        let id = s.execute("layer.smartObjects.convertToSmartObject", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("filter.blur.gaussianBlur", json!({"radius": 1.0})).unwrap();
        let mut app = PhotocraftApp::new(s, crate::Services::default());
        app.background_jobs = false;
        let smart = |app: &PhotocraftApp, doc: &Document| match &doc.layer(LayerId(id)).unwrap().content {
            LayerContent::Smart(sm) => sm.clone(),
            other => panic!("expected a smart object, got {other:?} ({})", app.ui.status),
        };
        let sm = smart(&app, &app.session.active().unwrap().doc);
        open_editor(&mut app, &egui::Context::default(), id, &sm, 0);
        let d = app.ui.dialogs.last_mut().expect("the filter's dialog opened");
        assert_eq!(d.fields.get("__preview"), Some(&json!(true)), "the dialog previews");
        d.fields.insert("radius".into(), json!(6.0));
        let dialog = d.id;

        crate::canvas::ensure_filter_preview(&mut app, 0, &egui::Context::default()).expect("a preview");
        let preview = app.filter_preview.as_ref().unwrap();
        assert_eq!(preview.key.command, "layer.smartFilter.setParams");
        // The dialog's own preview window matches it to the dialog by that command.
        let fields = &app.ui.dialogs.last().unwrap().fields;
        assert_eq!(preview_command(fields, "filter.blur.gaussianBlur"), preview.key.command);
        assert_eq!(preview_command(&serde_json::Map::new(), "filter.blur.gaussianBlur"), "filter.blur.gaussianBlur");
        let shown = preview.result.clone().expect("the preview's document");
        let filters = smart(&app, &shown).smart_filters;
        assert_eq!(filters.len(), 1, "the edited filter is replaced, not stacked");
        assert_eq!(filters[0].params.get("radius").and_then(Value::as_f64), Some(6.0));
        assert_eq!(smart(&app, &app.session.active().unwrap().doc).smart_filters[0].params["radius"], json!(1.0), "the document is untouched");

        crate::dialogs::confirm(&mut app, dialog).unwrap();
        let doc = &app.session.active().unwrap().doc;
        assert_eq!(smart(&app, doc).smart_filters.len(), 1);
        assert!(photocraft_compose::flatten(&shown).px == photocraft_compose::flatten(doc).px, "OK gives what the preview showed");
    }

    /// FILE-215-3: with the filter mask targeted, Move and Edit › Transform act on the smart object
    /// (no filter-mask target, so a move doesn't re-render the filters), and painting and filters
    /// still edit the filter mask.
    #[test]
    fn only_filter_mask_edits_carry_the_filter_mask_target() {
        let mut app = PhotocraftApp::new(Session::new(), Services::default());
        app.run("file.new", json!({"width": 32, "height": 32})).unwrap();
        app.run("layer.new.layer", json!({})).unwrap();
        app.run("edit.fill", json!({"contents": "color", "color": "#ff0000"})).unwrap();
        app.run("layer.smartObjects.convertToSmartObject", json!({})).unwrap();
        app.run("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
        let id = app.session.active().unwrap().active_layer.unwrap();
        app.select_filter_mask_target(Some(id.0));
        assert!(app.filter_mask_targeted());
        for cmd in [
            "layer.translate",
            "select.float",
            "edit.transform.rotate180",
            "filter.convertForSmartFilters",
            "image.applyImage",
            "filter.liquify",
            "filter.lastFilter",
            "image.adjustments.desaturate",
            "filter.render.flame",
            // fork(live-effects): filters add a new effect instead (UPSTREAM.md › Live Effects).
            "filter.blur.gaussianBlur",
            "filter.blur.average",
        ] {
            assert!(app.with_mask_target(cmd, json!({"dx": 1})).get("target").is_none(), "{cmd}");
        }
        for cmd in ["paint.stroke", "edit.fill", "edit.paste", "image.adjustments.invert", "image.adjustments.equalize"] {
            assert_eq!(app.with_mask_target(cmd, json!({}))["target"], "filterMask", "{cmd}");
        }
    }
}
