//! fork: the Layers panel's Finder (UPSTREAM.md › Finder Layers panel). A search field and type
//! chips (All, PIX, VEC, TXT, ADJ, SMO, FIL) above the list, a count with Expand all and
//! Collapse all, one row layout at every thumbnail size with each row's kind on its right in its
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
        "pixel" => Color32::from_rgb(0x6C, 0xB8, 0xF0),
        "vector" => Color32::from_rgb(0xF7, 0x97, 0x4A),
        "type" => Color32::from_rgb(0x45, 0xD4, 0x8A),
        "adjust" => Color32::from_rgb(0xF2, 0xC9, 0x4B),
        "smart" => Color32::from_rgb(0xC0, 0x8C, 0xFF),
        "fill" => Color32::from_rgb(0x3F, 0xD0, 0xC9),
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
    crate::layer_row_ui::paint_triangle(painter, c, open, if resp.hovered() { t.text } else { t.icon });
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

/// The row's kind on its right, ending at `right`, in compact rows with room to spare. Returns
/// where the name must now end.
pub(crate) fn kind_label(painter: &egui::Painter, t: &Tokens, (doc, l): (&Document, &Layer), rect: Rect, name_left: f32, right: f32) -> f32 {
    if !compact(painter.ctx()) || l.artboard().is_some() {
        return right;
    }
    let (text, kind_color) = kind_label_text(l, t);
    let color = if l.visible { kind_color } else { kind_color.gamma_multiply(0.5) };
    // A shape inside a Vector layer gets a small dot in the vector colour instead of repeating
    // "VEC" on every row; the Vector layer's own row keeps the label.
    if kind_of(l) == "vector" && photocraft_engine::hr_vector_layer::object_of(doc, l.id).is_some() {
        painter.circle_filled(pos2(right - 8.0, rect.center().y), 3.0, color);
        return right - 16.0;
    }
    let galley = painter.layout_no_wrap(text, crate::theme::medium(11.0), kind_color);
    let w = galley.size().x;
    if right - w - 8.0 - name_left < 70.0 {
        return right;
    }
    let pos = pos2(right - w - 4.0, rect.center().y - galley.size().y / 2.0);
    painter.galley(pos, galley, color);
    right - w - 10.0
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
    painter.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(242, 184, 75, 80));
}

/// One chip in its kind's colour (`kind` "" is All, in the accent); returns whether it was clicked.
fn chip(ui: &mut egui::Ui, t: &Tokens, kind: &str, label: &str, on: bool) -> bool {
    let own = if kind.is_empty() { t.text_dim } else { kind_color(kind, t) };
    let fill_on = if kind.is_empty() { t.accent } else { own };
    let color = if !on {
        own
    } else if kind.is_empty() {
        Color32::WHITE
    } else {
        Color32::from_rgb(0x1B, 0x1B, 0x1F)
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), crate::theme::medium(11.5), color);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 16.0, 22.0), Sense::click());
    let fill = if on {
        fill_on
    } else if resp.hovered() {
        t.hover
    } else {
        t.field
    };
    ui.painter().rect_filled(rect, 11.0, fill);
    if !on {
        ui.painter().rect_stroke(rect, 11.0, Stroke::new(1.0, t.field_border), StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    resp.clicked()
}

/// A small text button (Expand all, Collapse all).
fn text_button(ui: &mut egui::Ui, t: &Tokens, label: &str) -> bool {
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(11.5), t.text_dim);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 10.0, 20.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 4.0, t.hover);
    }
    let color = if resp.hovered() { t.text } else { t.text_dim };
    ui.painter().galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, color);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    resp.clicked()
}

fn count(app: &PhotocraftApp, layers: &[Layer], depth: usize, all: &mut usize, hits: &mut usize) {
    for l in layers {
        *all += 1;
        if matches(app, l) {
            *hits += 1;
        }
        if depth < 64
            && let Some(kids) = l.children()
        {
            count(app, kids, depth + 1, all, hits);
        }
    }
}

fn any_effects(layers: &[Layer], depth: usize) -> bool {
    layers.iter().any(|l| has_effects(l) || (depth < 64 && l.children().is_some_and(|k| any_effects(k, depth + 1))))
}

fn first_group(layers: &[Layer]) -> Option<LayerId> {
    layers.iter().find_map(|l| if l.is_group() && l.frame.is_none() { Some(l.id) } else { l.children().and_then(first_group) })
}

/// Draw the Finder: the search field, the type chips, then the count with Expand all / Collapse all.
pub(crate) fn bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, doc: &Document) {
    let t = Tokens::get(ui.ctx());
    let small = !t.pro;
    ui.ctx().data_mut(|d| {
        d.insert_temp(query_id(), app.ui.layers_panel_options.hr_find_text.clone());
        d.insert_temp(compact_id(), small);
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.add_space(6.0);
        let id = ui.scope_id().with("hr-layers-find");
        let has = !app.ui.layers_panel_options.hr_find_text.is_empty();
        let width = (ui.available_width() - 6.0 - if has { 26.0 } else { 0.0 }).max(60.0);
        let resp = crate::widgets::text_field(ui, id, &mut app.ui.layers_panel_options.hr_find_text, tl!("Find a layer"), width, false);
        if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.ui.layers_panel_options.hr_find_text.clear();
        }
        if has && crate::icons::button(ui, "x", 22.0, false, tl!("Clear search")).clicked() {
            app.ui.layers_panel_options.hr_find_text.clear();
        }
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (k, label) in KINDS {
            let on = app.ui.layers_panel_options.hr_find_kind == k;
            if chip(ui, &t, k, label, on) {
                app.ui.layers_panel_options.hr_find_kind = k.to_string();
            }
        }
    });
    ui.add_space(4.0);
    let (mut all, mut hits) = (0, 0);
    count(app, &doc.layers, 0, &mut all, &mut hits);
    let lang = crate::i18n::current();
    let text = if active(app) {
        crate::i18n::fmt(tl!("{hits} of {all} layers"), &[("hits", &hits.to_string()), ("all", &all.to_string())])
    } else {
        crate::i18n::trn(lang, all as u64, "{n} layer", "{n} layers")
    };
    ui.horizontal(|ui| {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(text).size(11.5).color(t.text_faint));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.x = 0.0;
            let group = first_group(&doc.layers);
            let any_fx = any_effects(&doc.layers, 0);
            for (label, open) in [(tl!("Collapse all"), false), (tl!("Expand all"), true)] {
                if !text_button(ui, &t, label) {
                    continue;
                }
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
    });
    ui.add_space(4.0);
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
