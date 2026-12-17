//! fork(layers-panel): the Layers panel's Finder (UPSTREAM.md › Finder Layers panel; docs/fork/layers-panel.md).
//! The header line: a search field, a type menu (All, PIX, VEC, TXT, ADJ, SMO, FIL), the view and
//! All Artboards buttons, the count and one Expand all / Collapse all toggle button; one row layout at every thumbnail size with each row's kind on its right in its
//! kind's colour, and the matched part of a name highlighted. While searching or filtering, a row shows when it
//! matches or holds a match, with every group open. The criteria live in `LayersPanelOptions`
//! (`hrFindText` is not saved, `hrFindKind` is), so the control channel can read and set them.

use egui::{Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use photocraft_doc::{Document, Fill, Layer, LayerContent, LayerId};
use serde_json::json;

use crate::PhotocraftApp;
use crate::theme::Tokens;

/// The type chips: (kind id, label). "" is All.
pub(crate) const KINDS: [(&str, &str); 7] =
    [("", "All"), ("pixel", "PIX"), ("vector", "VEC"), ("type", "TXT"), ("adjust", "ADJ"), ("smart", "SMO"), ("fill", "FIL")];

/// Where a Finder row's slot (group triangle or clip arrow) starts, from the row's left edge.
pub(crate) const SLOT_X: f32 = 32.0;

/// The narrow column for the clip arrow, before the triangle slot on every Finder row, so a
/// clipped group or a clipped layer with effects shows both.
pub(crate) const CLIP_W: f32 = 10.0;

/// fork(layers-panel): where the nesting line of level `d` runs in a Finder row starting at `left`: right
/// under the triangle of the group (or layer with effects) at that level, so a line always belongs to an
/// arrow (UPSTREAM.md › Effect rows line up). `step` is one level's indent.
pub(crate) fn nest_line_x(left: f32, d: usize, step: f32) -> f32 {
    (left + SLOT_X + CLIP_W + d as f32 * step + crate::layer_tree_ui::TRIANGLE_W / 2.0 - 1.0).round() + 0.5
}

/// How far Finder rows' thumbnails moved right for [`CLIP_W`]; sub-rows (effects) follow it.
pub(crate) fn clip_shift(ctx: &egui::Context) -> f32 {
    if compact(ctx) { CLIP_W } else { 0.0 }
}

fn compact_id() -> egui::Id {
    egui::Id::unique("hr-layers-finder-compact")
}

/// Whether this frame's rows use the Finder layout (every theme but Pro, at every thumbnail size).
pub(crate) fn compact(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(compact_id())).unwrap_or(false)
}

fn query_id() -> egui::Id {
    egui::Id::unique("hr-layers-finder-query")
}

/// The chip kind `l` counts as.
pub(crate) fn kind_of(l: &Layer) -> &'static str {
    match &l.content {
        LayerContent::Raster(_) => "pixel",
        LayerContent::Fill(Fill::Solid(_)) if l.vector_mask.is_some() => "vector",
        LayerContent::Fill(_) => "fill",
        LayerContent::Shape(_) => "vector",
        LayerContent::Group(_) if photocraft_engine::hr_vector_layer::is_vector_layer(l) => "vector",
        LayerContent::Group(_) => "group",
        LayerContent::Text(_) => "type",
        LayerContent::Adjustment(_) => "adjust",
        LayerContent::Smart(sm) if photocraft_engine::fx_layer_cmds::is_effect(sm) => "adjust",
        LayerContent::Smart(_) => "smart",
    }
}

/// The colour of a kind (an id from [`kind_of`]), so pixels, vectors, type, adjustments, smart
/// objects and fills tell apart at a glance, in the rows and on the chips.
pub(crate) fn kind_color(kind: &str, t: &Tokens) -> Color32 {
    match kind {
        "pixel" => crate::hr_tokens::kind::PIXEL,
        "vector" => crate::hr_tokens::kind::VECTOR,
        "type" => crate::hr_tokens::kind::TYPE,
        "adjust" => crate::hr_tokens::kind::ADJUST,
        "smart" => crate::hr_tokens::kind::SMART,
        "fill" => crate::hr_tokens::kind::FILL,
        _ => t.text_faint,
    }
}

/// The three-letter kind on the row's right, and its colour. A clip shows by its arrow, not here.
fn kind_label_text(l: &Layer, t: &Tokens) -> (String, Color32) {
    let kind = kind_of(l);
    let text = match kind {
        "pixel" => "PIX",
        "vector" => "VEC",
        "type" => "TXT",
        "adjust" => "ADJ",
        "smart" => "SMO",
        "fill" => "FIL",
        _ if l.frame.is_some() => "FRM",
        _ if l.artboard().is_some() => "ART",
        _ => "GRP",
    };
    (text.to_string(), kind_color(kind, t))
}

/// `l`'s colour label, or else the nearest enclosing group's, so a labelled group's contents show
/// its colour too.
pub(crate) fn effective_label(doc: &Document, l: &Layer) -> photocraft_doc::LabelColor {
    use photocraft_doc::LabelColor;
    fn rec(layers: &[Layer], id: LayerId, inherited: LabelColor, depth: usize) -> Option<LabelColor> {
        for x in layers {
            let own = if x.label == LabelColor::None { inherited } else { x.label };
            if x.id == id {
                return Some(own);
            }
            if depth < 64
                && let Some(kids) = x.children()
                && let Some(found) = rec(kids, id, own, depth + 1)
            {
                return Some(found);
            }
        }
        None
    }
    if l.label != LabelColor::None {
        return l.label;
    }
    rec(&doc.layers, l.id, LabelColor::None, 0).unwrap_or(LabelColor::None)
}

/// Whether `l` has an effects list under its row (effects, live effects or Smart Filters).
pub(crate) fn has_effects(l: &Layer) -> bool {
    !l.effects.items.is_empty() || crate::smart_ui::has_filters(l)
}

/// fork(layers-panel, live-effects): true when `l`'s effects list got a new effect since the last frame (it opens a folded list),
/// so an added effect shows even in a folded list (UPSTREAM.md › Effects fold like a group).
pub(crate) fn open_on_new_effect(ctx: &egui::Context, l: &Layer, folded: bool, actions: &mut Vec<(String, serde_json::Value)>) -> bool {
    let count = l.effects.items.len() + l.filter_stack().map_or(0, |sm| sm.smart_filters.len());
    let id = egui::Id::unique("hr-fx-count").with(l.id.0);
    let before = ctx.data(|d| d.get_temp::<usize>(id));
    ctx.data_mut(|d| d.insert_temp(id, count));
    let grew = before.is_some_and(|b| count > b);
    if grew && folded {
        actions.push(("layer.setEffectsExpanded".into(), json!({"layer": l.id.0, "expanded": true})));
        if group_closed(l) {
            actions.push(("layer.setExpanded".into(), json!({"layer": l.id.0, "expanded": true})));
        }
    }
    grew
}

/// fork(layers-panel, live-effects): whether `l` is a closed group: its Effects row closes with its contents,
/// under the one arrow (UPSTREAM.md › Effect rows in Layers).
pub(crate) fn group_closed(l: &Layer) -> bool {
    matches!(&l.content, photocraft_doc::LayerContent::Group(g) if !g.expanded)
}

/// The triangle that opens and closes `l`'s effects list, in the row's slot at `x`. Alt-click sets
/// every layer's list. Returns whether it was clicked, so the row doesn't also select.
pub(crate) fn effects_disclosure(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    row: Rect,
    x: f32,
    l: &Layer,
    open: bool,
    actions: &mut Vec<(String, serde_json::Value)>,
) -> bool {
    let t = Tokens::get(ui.ctx());
    let hit = crate::layer_tree_ui::triangle_rect(row, x);
    let resp = ui.interact(hit, ui.scope_id().with(("hr-fx-disclosure", l.id.0)), Sense::click());
    let c = pos2(x + crate::layer_tree_ui::TRIANGLE_W / 2.0 - 1.0, row.center().y);
    // The same triangle as a group's (UPSTREAM.md › Effects fold like a group).
    crate::layer_tree_ui::paint_disclosure(painter, c, open, if resp.hovered() { t.text } else { t.icon });
    let clicked = resp.clicked();
    if clicked {
        let all = ui.input(|i| i.modifiers.alt);
        actions.push(("layer.setEffectsExpanded".into(), json!({"layer": l.id.0, "expanded": !open, "all": all})));
    }
    let tip = if open { tl!("Hide the layer's effects") } else { tl!("Show the layer's effects") };
    resp.on_hover_text(tip).widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    clicked
}

/// Whether the panel is searching or filtering by type.
pub(crate) fn active(app: &PhotocraftApp) -> bool {
    let o = &app.ui.layers_panel_options;
    !o.hr_find_text.trim().is_empty() || !o.hr_find_kind.is_empty()
}

fn matches(app: &PhotocraftApp, l: &Layer) -> bool {
    let o = &app.ui.layers_panel_options;
    let q = o.hr_find_text.trim().to_lowercase();
    (q.is_empty() || l.name.to_lowercase().contains(&q)) && (o.hr_find_kind.is_empty() || kind_of(l) == o.hr_find_kind)
}

/// Whether `l` or anything inside it matches (bounded by the document's own nesting).
fn keeps(app: &PhotocraftApp, l: &Layer, depth: usize) -> bool {
    if matches(app, l) {
        return true;
    }
    depth < 64 && l.children().is_some_and(|c| c.iter().any(|k| keeps(app, k, depth + 1)))
}

/// The panel's rows under the Finder: `rows` unchanged when nothing is searched, else every row
/// (all groups open) that matches or holds a match. A Type Mask's working text stays out, as in
/// `layer_tree_ui::panel_rows`.
pub(crate) fn rows<'a>(app: &PhotocraftApp, doc: &'a Document, rows: Vec<(usize, &'a Layer)>) -> Vec<(usize, &'a Layer)> {
    if !active(app) {
        return rows;
    }
    let working = app.ui.text_edit.as_ref().filter(|ed| ed.mask).map(|ed| ed.layer);
    crate::layer_tree_ui::display_rows(doc, true).into_iter().filter(|(_, l)| Some(l.id.0) != working && keeps(app, l, 0)).collect()
}

/// The row's kind (PIX, VEC…) right-aligned in its column `slot`, in Finder rows.
pub(crate) fn kind_label(painter: &egui::Painter, t: &Tokens, (doc, l): (&Document, &Layer), slot: Rect) {
    if !compact(painter.ctx()) || l.artboard().is_some() {
        return;
    }
    let (text, kind_color) = kind_label_text(l, t);
    let color = if l.visible { kind_color } else { kind_color.gamma_multiply(0.5) };
    // A shape inside a Vector layer gets a small dot in the vector colour instead of repeating
    // "VEC" on every row (centred in the column); the Vector layer's own row keeps the label.
    if kind_of(l) == "vector" && photocraft_engine::hr_vector_layer::object_of(doc, l.id).is_some() {
        painter.circle_filled(slot.center(), 3.0, color);
        return;
    }
    // Monospaced and right-aligned in a fixed column, so every code is as wide and the columns
    // beside it line up.
    let galley = painter.layout_no_wrap(text, crate::theme::mono(11.0), kind_color);
    painter.galley(pos2(slot.right() - galley.size().x, slot.center().y - galley.size().y / 2.0), galley, color);
}

/// Width of the kind column: three monospaced letters.
pub(crate) fn kind_column_width(painter: &egui::Painter) -> f32 {
    painter.layout_no_wrap("PIX".into(), crate::theme::mono(11.0), Color32::WHITE).size().x
}

/// The search text the rows highlight this frame (set by [`bar`]).
fn query(ctx: &egui::Context) -> String {
    ctx.data(|d| d.get_temp::<String>(query_id())).unwrap_or_default()
}

/// A soft highlight behind the part of `name` the search matched, for a name galley laid out at
/// `pos` in `font`. Called before the name is painted.
pub(crate) fn paint_match(painter: &egui::Painter, name: &str, font: egui::FontId, pos: egui::Pos2, h: f32) {
    let q = query(painter.ctx());
    let q = q.trim();
    if q.is_empty() {
        return;
    }
    let lower = name.to_lowercase();
    let Some(start) = lower.find(&q.to_lowercase()) else { return };
    // Lower-casing can change byte lengths; only highlight when the offsets fall on the name's own
    // char boundaries.
    let end = start.saturating_add(q.len());
    let (Some(pre), Some(hit)) = (name.get(..start), name.get(start..end)) else { return };
    let w = |s: &str| painter.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x;
    let x0 = pos.x + w(pre);
    let r = Rect::from_min_size(pos2(x0 - 1.0, pos.y), vec2(w(hit) + 2.0, h));
    painter.rect_filled(r, 2.0, crate::hr_tokens::FIND_MATCH);
}

/// The full name of a type filter, shown beside its code in the type menu.
fn kind_name(kind: &str) -> &'static str {
    match kind {
        "pixel" => "Pixel",
        "vector" => "Vector",
        "type" => "Type",
        "adjust" => "Adjustment",
        "smart" => "Smart Object",
        "fill" => "Fill",
        _ => "All layers",
    }
}

/// The colour a type filter's code is written in ("" is All, in the normal text colour).
fn kind_text(kind: &str, t: &Tokens) -> Color32 {
    if kind.is_empty() { t.text } else { kind_color(kind, t) }
}

/// The box every control on the Finder line is drawn in, like the search field's.
pub(crate) fn field_box(ui: &egui::Ui, t: &Tokens, rect: Rect, hovered: bool) {
    let fill = if hovered { t.hover } else { t.field };
    crate::widgets::surface(ui, rect, fill, false);
    if !t.bevel {
        ui.painter().rect_stroke(rect, t.radius_sm, Stroke::new(1.0, t.field_border), StrokeKind::Inside);
    }
}

/// Width of the type menu's button for `kind`.
fn kind_button_width(ui: &egui::Ui, kind: &str) -> f32 {
    let label = KINDS.iter().find(|(k, _)| *k == kind).map_or("All", |(_, l)| l);
    ui.painter().layout_no_wrap(label.to_string(), crate::theme::mono(12.0), Color32::WHITE).size().x + 34.0
}

/// The type menu's width: room for a code and its name, no more.
const MENU_W: f32 = 140.0;

/// The type filter as a dropdown: "All ⌄", its items the type codes in their colours.
fn kind_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui, t: &Tokens, w: f32, h: f32) {
    let current = app.ui.layers_panel_options.hr_find_kind.clone();
    let label = KINDS.iter().find(|(k, _)| *k == current).map_or("All", |(_, l)| l);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    field_box(ui, t, rect, resp.hovered());
    let galley = ui.painter().layout_no_wrap(label.to_string(), crate::theme::mono(12.0), kind_text(&current, t));
    ui.painter().galley(pos2(rect.left() + 10.0, rect.center().y - galley.size().y / 2.0), galley, kind_text(&current, t));
    let chev = Rect::from_center_size(pos2(rect.right() - 13.0, rect.center().y), vec2(12.0, 12.0));
    crate::icons::paint(ui, chev, "chevron-down", 12.0, t.text_dim);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, format!("Layer type: {}", kind_name(&current))));
    let parent = ui.layer_id();
    let mut picked: Option<&str> = None;
    egui::Popup::menu(&resp).align(egui::RectAlign::BOTTOM_START).gap(4.0).close_behavior(egui::PopupCloseBehavior::CloseOnClick).show(|ui| {
        crate::press_menu::above_parent_ui(parent, ui);
        ui.set_min_width(150.0);
        ui.spacing_mut().item_spacing.y = 1.0;
        for (k, code) in KINDS {
            let (r, item) = ui.allocate_exact_size(vec2(MENU_W, 24.0), Sense::click());
            let on = k == current;
            if item.hovered() {
                ui.painter().rect_filled(r, 4.0, t.hover);
            } else if on {
                ui.painter().rect_filled(r, 4.0, t.accent.gamma_multiply(0.25));
            }
            let g = ui.painter().layout_no_wrap(code.to_string(), crate::theme::mono(12.0), kind_text(k, t));
            ui.painter().galley(pos2(r.left() + 10.0, r.center().y - g.size().y / 2.0), g, kind_text(k, t));
            let name = ui.painter().layout_no_wrap(kind_name(k).to_string(), egui::FontId::proportional(12.0), t.text_dim);
            ui.painter().galley(pos2(r.left() + 48.0, r.center().y - name.size().y / 2.0), name, t.text_dim);
            item.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, kind_name(k)));
            if item.clicked() {
                picked = Some(k);
            }
        }
    });
    if let Some(k) = picked {
        app.ui.layers_panel_options.hr_find_kind = k.to_string();
    }
}

/// Expand all / Collapse all as ONE toggle button. Its icon shows what a click does: chevrons
/// pointing in (collapse) while anything is open, pointing out (expand) when all is closed.
fn fold_button(ui: &mut egui::Ui, t: &Tokens, any_open: bool, side: f32) -> bool {
    let tip = if any_open { tl!("Collapse all") } else { tl!("Expand all") };
    let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    field_box(ui, t, rect, resp.hovered());
    let color = if resp.hovered() { t.text } else { t.text_dim };
    let stroke = Stroke::new(1.5, color);
    let p = ui.painter();
    let c = rect.center();
    let (w, h) = (4.0, 2.5);
    // Two chevrons, above and below the centre: pointing to the centre (collapse) or away (expand).
    for dir in [-1.0f32, 1.0] {
        let (tip_y, base_y) = if any_open { (c.y + dir * 1.8, c.y + dir * (1.8 + h)) } else { (c.y + dir * (2.2 + h), c.y + dir * 2.2) };
        p.line_segment([pos2(c.x - w, base_y), pos2(c.x, tip_y)], stroke);
        p.line_segment([pos2(c.x, tip_y), pos2(c.x + w, base_y)], stroke);
    }
    // A short rule through the middle while collapsing, like a fold line.
    if any_open {
        p.line_segment([pos2(c.x - w - 1.5, c.y), pos2(c.x + w + 1.5, c.y)], Stroke::new(1.0, color.gamma_multiply(0.6)));
    }
    let resp = resp.on_hover_text(tip);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    resp.clicked()
}

/// Whether any group or effects list is open (artboards and frames don't count: they have no
/// triangle in the panel).
fn any_open(layers: &[Layer], fx_closed: &[LayerId], depth: usize) -> bool {
    layers.iter().any(|l| {
        let group_open = matches!(&l.content, LayerContent::Group(g) if g.expanded) && l.frame.is_none() && l.artboard().is_none();
        group_open || (has_effects(l) && !fx_closed.contains(&l.id)) || (depth < 64 && l.children().is_some_and(|k| any_open(k, fx_closed, depth + 1)))
    })
}

/// The count on the Finder line: (layers the list can show, how many of them match). It counts
/// what the rows count: the active artboard's layers (every board's under All Artboards), never
/// an artboard itself, the shapes a live effect draws, or what a frame or a per-frame layer holds.
fn count(app: &PhotocraftApp, ctx: &egui::Context, doc: &Document) -> (usize, usize) {
    let rows: Vec<_> = crate::layer_tree_ui::display_rows(doc, true)
        .into_iter()
        .filter(|(_, l)| !photocraft_engine::cmd::hr_vector_fx::is_generated(l))
        .collect();
    let rows = super::hr_artboards::scope_rows(app, ctx, rows);
    rows.iter().filter(|(_, l)| l.artboard().is_none()).fold((0, 0), |(all, hits), (_, l)| (all + 1, hits + usize::from(matches(app, l))))
}

fn any_effects(layers: &[Layer], depth: usize) -> bool {
    layers.iter().any(|l| has_effects(l) || (depth < 64 && l.children().is_some_and(|k| any_effects(k, depth + 1))))
}

fn first_group(layers: &[Layer]) -> Option<LayerId> {
    layers.iter().find_map(|l| if l.is_group() && l.frame.is_none() { Some(l.id) } else { l.children().and_then(first_group) })
}

/// Draw the Finder on one line: the search field, the type menu, the view and All Artboards
/// buttons, a divider, the count, and the Expand all / Collapse all toggle. (Blend mode, Opacity
/// and Fill are in Properties: `hr_props_blend`.)
pub(crate) fn bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, doc: &Document) {
    let t = Tokens::get(ui.ctx());
    let small = !t.pro;
    ui.ctx().data_mut(|d| {
        d.insert_temp(query_id(), app.ui.layers_panel_options.hr_find_text.clone());
        d.insert_temp(compact_id(), small);
    });
    let (all, hits) = count(app, ui.ctx(), doc);
    let lang = crate::i18n::current();
    let text = if active(app) {
        crate::i18n::fmt(tl!("{hits} of {all} layers"), &[("hits", &hits.to_string()), ("all", &all.to_string())])
    } else {
        crate::i18n::trn(lang, all as u64, "{n} layer", "{n} layers")
    };
    let h = crate::widgets::TEXT_FIELD_H;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        // fork(layers-panel): one header line (UPSTREAM.md › Layers header grid): search, type menu, view button,
        // All Artboards (when the document has artboards), the count, and the fold button at the
        // right edge. The search field takes what is left; the count gives way first.
        let gap = super::layers::HR_GRID_GAP;
        let btn = super::layers::HR_GRID_BTN;
        let kind_w = kind_button_width(ui, &app.ui.layers_panel_options.hr_find_kind);
        let count_g = ui.painter().layout_no_wrap(text.clone(), egui::FontId::proportional(12.0), t.text_faint);
        let avail = ui.available_width();
        let view_w = super::hr_layers_controls::view_button_width(btn, gap); // fork: UPSTREAM.md › Shy layers
        let boards = super::hr_artboards::all_button_width(app) > 0.0;
        let boards_w = if boards { btn + gap } else { 0.0 };
        let fixed = gap + kind_w + gap + view_w + boards_w + gap + btn;
        let count_w = 1.0 + 2.0 * gap + count_g.size().x;
        let show_count = avail - fixed - count_w >= 140.0;
        let search_w = (avail - fixed - if show_count { count_w } else { 0.0 }).max(56.0);

        let id = ui.scope_id().with("hr-layers-find");
        let has = !app.ui.layers_panel_options.hr_find_text.is_empty();
        let (resp, field) = crate::widgets::text_field_with_trailing(
            ui,
            id,
            &mut app.ui.layers_panel_options.hr_find_text,
            tl!("Find a layer"),
            search_w,
            if has { 18.0 } else { 0.0 },
        );
        if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.ui.layers_panel_options.hr_find_text.clear();
        }
        if has {
            let x = Rect::from_center_size(pos2(field.right() - 12.0, field.center().y), vec2(16.0, 16.0));
            let xr = ui.interact(x, id.with("clear"), Sense::click());
            crate::icons::paint(ui, x, "x", 12.0, if xr.hovered() { t.text } else { t.text_dim });
            if xr.on_hover_text(tl!("Clear search")).clicked() {
                app.ui.layers_panel_options.hr_find_text.clear();
            }
        }
        ui.add_space(gap);
        kind_menu(app, ui, &t, kind_w, h);
        ui.add_space(gap);
        super::hr_layers_controls::view_button(app, ui, &t, btn);
        ui.add_space(gap);
        if boards {
            super::hr_artboards::all_button(app, ui, btn);
            ui.add_space(gap);
        }
        if show_count {
            let (div, _) = ui.allocate_exact_size(vec2(1.0, h), Sense::hover());
            ui.painter().line_segment([pos2(div.center().x, div.top() + 3.0), pos2(div.center().x, div.bottom() - 3.0)], Stroke::new(1.0, t.field_border));
            ui.add_space(2.0 * gap);
            let (r, _) = ui.allocate_exact_size(vec2(count_g.size().x, h), Sense::hover());
            ui.painter().galley(pos2(r.left(), r.center().y - count_g.size().y / 2.0), count_g, t.text_faint);
        }
        ui.add_space(gap);
        let group = first_group(&doc.layers);
        let any_fx = any_effects(&doc.layers, 0);
        let fx_closed = app.session.active().map(|st| st.fx_collapsed.clone()).unwrap_or_default();
        let open_now = any_open(&doc.layers, &fx_closed, 0);
        if fold_button(ui, &t, open_now, btn) {
            let open = !open_now;
            // Groups and effects lists alike.
            if let Some(g) = group
                && let Err(e) = app.run("layer.setExpanded", json!({"layer": g.0, "expanded": open, "all": true}))
            {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            if any_fx && let Err(e) = app.run("layer.setEffectsExpanded", json!({"expanded": open, "all": true})) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
        }
    });
    ui.add_space(6.0);
}

/// One-time switch to compact (Small) rows, which the Finder layout is designed around. Later
/// changes in Panel Options stay as he sets them.
pub(crate) fn migrate(app: &mut PhotocraftApp) {
    let o = &mut app.ui.layers_panel_options;
    if !o.hr_finder_migrated {
        o.hr_finder_migrated = true;
        o.thumbnail_size = crate::state::LayerThumbnailSize::Small;
        crate::layers_panel_ui::persist_options(app);
    }
}
