//! fork: the Layers panel's Finder (UPSTREAM.md › Finder Layers panel). A search field and type
//! chips (All, Pixel, Vector, Type, Adjust, Smart) above the list, a count with Expand all and
//! Collapse all, compact rows with a colour bar per top-level layer, each row's kind on its right,
//! and the matched part of a name highlighted. While searching or filtering, a row shows when it
//! matches or holds a match, with every group open. The criteria live in `LayersPanelOptions`
//! (`hrFindText` is not saved, `hrFindKind` is), so the control channel can read and set them.

use std::collections::HashMap;

use egui::{Color32, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use photocraft_doc::{Document, Fill, Layer, LayerContent, LayerId};
use serde_json::json;

use crate::PhotocraftApp;
use crate::theme::Tokens;

/// The type chips: (kind id, label). "" is All.
pub(crate) const KINDS: [(&str, &str); 6] = [("", "All"), ("pixel", "Pixel"), ("vector", "Vector"), ("type", "Type"), ("adjust", "Adjust"), ("smart", "Smart")];

/// One colour per top-level layer, repeating, so the layers that belong together read at a glance.
const BARS: [Color32; 7] = [
    Color32::from_rgb(0xB5, 0x7C, 0xFF),
    Color32::from_rgb(0x6C, 0xB8, 0xF0),
    Color32::from_rgb(0x45, 0xD4, 0x8A),
    Color32::from_rgb(0xF2, 0xB8, 0x4B),
    Color32::from_rgb(0xFF, 0x8F, 0x66),
    Color32::from_rgb(0x7A, 0xA2, 0xFF),
    Color32::from_rgb(0xE8, 0x79, 0xC6),
];

/// Width of the colour bar at the row's left edge.
const BAR_W: f32 = 3.0;

/// Where a Finder row's slot (group triangle or clip arrow) starts, from the row's left edge.
pub(crate) const SLOT_X: f32 = 40.0;
/// Where the colour bar starts, from the row's left edge (right of the eye).
const BAR_X: f32 = 32.0;

fn compact_id() -> egui::Id {
    egui::Id::unique("hr-layers-finder-compact")
}

/// Whether this frame's rows use the Finder's compact layout (Small thumbnails, not the Pro theme).
pub(crate) fn compact(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(compact_id())).unwrap_or(false)
}

/// A Finder thumbnail's soft corners and hairline frame, drawn over the square thumbnail in the
/// row's own background colour.
pub(crate) fn round_thumb(painter: &egui::Painter, t: &Tokens, r: Rect, selected: bool, hovered: bool) {
    let bg = if selected {
        blend(t.dock, t.row_selected)
    } else if hovered {
        blend(blend(t.dock, t.hover.gamma_multiply(0.5)), t.accent.gamma_multiply(0.12))
    } else {
        t.dock
    };
    painter.rect_stroke(r.expand(1.0), 5.0, Stroke::new(2.0, bg), StrokeKind::Inside);
    painter.rect_stroke(r, 4.0, Stroke::new(1.0, t.field_border.gamma_multiply(0.6)), StrokeKind::Inside);
}

/// `top` painted over `base` (both premultiplied), as the row background does.
fn blend(base: Color32, top: Color32) -> Color32 {
    let a = top.a() as u32;
    let mix = |b: u8, f: u8| (f as u32 + b as u32 * (255 - a) / 255).min(255) as u8;
    Color32::from_rgb(mix(base.r(), top.r()), mix(base.g(), top.g()), mix(base.b(), top.b()))
}

fn query_id() -> egui::Id {
    egui::Id::unique("hr-layers-finder-query")
}

/// The chip kind `l` counts as.
pub(crate) fn kind_of(l: &Layer) -> &'static str {
    match &l.content {
        LayerContent::Raster(_) => "pixel",
        LayerContent::Fill(Fill::Solid(_)) if l.vector_mask.is_some() => "vector",
        LayerContent::Fill(_) => "pixel",
        LayerContent::Shape(_) => "vector",
        LayerContent::Group(_) if photocraft_engine::hr_vector_layer::is_vector_layer(l) => "vector",
        LayerContent::Group(_) => "group",
        LayerContent::Text(_) => "type",
        LayerContent::Adjustment(_) => "adjust",
        LayerContent::Smart(sm) if photocraft_engine::fx_layer_cmds::is_effect(sm) => "adjust",
        LayerContent::Smart(_) => "smart",
    }
}

/// The short kind label on the row's right.
fn kind_label_text(l: &Layer) -> String {
    let kind = match &l.content {
        LayerContent::Raster(_) => tl!("Pixel"),
        LayerContent::Fill(Fill::Solid(_)) if l.vector_mask.is_some() => tl!("Vector"),
        LayerContent::Fill(_) => tl!("Fill"),
        LayerContent::Shape(_) => tl!("Vector"),
        LayerContent::Group(_) if photocraft_engine::hr_vector_layer::is_vector_layer(l) => tl!("Vector layer"),
        LayerContent::Group(_) if l.frame.is_some() => tl!("Frame"),
        LayerContent::Group(_) if l.artboard().is_some() => tl!("Artboard"),
        LayerContent::Group(_) => tl!("Group"),
        LayerContent::Text(_) => tl!("Type"),
        LayerContent::Adjustment(_) => tl!("Adjustment"),
        LayerContent::Smart(sm) if photocraft_engine::fx_layer_cmds::is_effect(sm) => tl!("Effects"),
        LayerContent::Smart(_) => tl!("Smart Object"),
    };
    if l.clipped { format!("{kind} · {}", tl!("clipped")) } else { kind.to_string() }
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

/// The colour bar for each row that gets one. It marks what belongs together, so a plain stack of
/// single layers stays calm: a layer with a colour label (Layers › colour menu) gets that colour,
/// and so does everything inside it unless it has its own; otherwise a top-level group or Vector
/// layer with contents gets the next colour of the palette, shared by everything inside it. Other
/// layers get no bar.
pub(crate) fn bar_colors(doc: &Document, t: &Tokens) -> HashMap<LayerId, Color32> {
    fn rec(layers: &[Layer], inherited: Option<Color32>, t: &Tokens, depth: usize, out: &mut HashMap<LayerId, Color32>) {
        for l in layers {
            let c = t.layer_label_colors(l.label).map(|(swatch, _)| swatch).or(inherited);
            if let Some(c) = c {
                out.insert(l.id, c);
            }
            if depth < 64
                && let Some(kids) = l.children()
            {
                rec(kids, c, t, depth + 1, out);
            }
        }
    }
    let mut out = HashMap::new();
    let mut next = 0usize;
    for l in doc.layers.iter().rev() {
        let label = t.layer_label_colors(l.label).map(|(swatch, _)| swatch);
        let container = l.children().is_some_and(|k| !k.is_empty()) && l.artboard().is_none();
        let c = label.or_else(|| {
            container.then(|| {
                let c = BARS.get(next % BARS.len()).copied().unwrap_or(BARS[0]);
                next += 1;
                c
            })
        });
        if let Some(c) = c {
            out.insert(l.id, c);
        }
        if let Some(kids) = l.children() {
            rec(kids, c, t, 1, &mut out);
        }
    }
    out
}

/// The colour bar at the left edge of a drawn row.
pub(crate) fn paint_bar(ui: &egui::Ui, colors: &HashMap<LayerId, Color32>, l: &Layer, rect: Rect) {
    let Some(&c) = colors.get(&l.id) else { return };
    if !compact(ui.ctx()) {
        return;
    }
    let bar = Rect::from_min_max(pos2(rect.left() + BAR_X, rect.top() + 7.0), pos2(rect.left() + BAR_X + BAR_W, rect.bottom() - 7.0));
    let c = if l.visible { c } else { c.gamma_multiply(0.45) };
    ui.painter().rect_filled(bar, 1.5, c);
}

/// The row's kind on its right, ending at `right`, in compact rows with room to spare. Returns
/// where the name must now end.
pub(crate) fn kind_label(painter: &egui::Painter, t: &Tokens, l: &Layer, rect: Rect, name_left: f32, right: f32) -> f32 {
    if !compact(painter.ctx()) || l.artboard().is_some() {
        return right;
    }
    let text = kind_label_text(l);
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(11.0), t.text_faint);
    let w = galley.size().x;
    if right - w - 8.0 - name_left < 70.0 {
        return right;
    }
    let pos = pos2(right - w - 4.0, rect.center().y - galley.size().y / 2.0);
    let color = if l.visible { t.text_faint } else { t.text_faint.gamma_multiply(0.6) };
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

/// One chip; returns whether it was clicked.
fn chip(ui: &mut egui::Ui, t: &Tokens, label: &str, on: bool) -> bool {
    let font = egui::FontId::proportional(12.0);
    let color = if on { Color32::WHITE } else { t.text_dim };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, color);
    let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 18.0, 22.0), Sense::click());
    let fill = if on {
        t.accent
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

fn first_group(layers: &[Layer]) -> Option<LayerId> {
    layers.iter().find_map(|l| if l.is_group() && l.frame.is_none() { Some(l.id) } else { l.children().and_then(first_group) })
}

/// Draw the Finder: the search field, the type chips, then the count with Expand all / Collapse all.
pub(crate) fn bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, doc: &Document) {
    let t = Tokens::get(ui.ctx());
    let small = app.ui.layers_panel_options.thumbnail_size == crate::state::LayerThumbnailSize::Small && !t.pro;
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
            if chip(ui, &t, tl!(label), on) {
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
            for (label, open) in [(tl!("Collapse all"), false), (tl!("Expand all"), true)] {
                if text_button(ui, &t, label)
                    && let Some(g) = group
                    && let Err(e) = app.run("layer.setExpanded", json!({"layer": g.0, "expanded": open, "all": true}))
                {
                    app.ui.status = e;
                    app.ui.status_error = true;
                }
            }
        });
    });
    ui.add_space(4.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, t.separator);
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
