//! fork(toolbar): Edit › Keyboard Shortcuts and Menus › Toolbar as a visual editor (UPSTREAM.md ›
//! Toolbar editor). A live preview of the toolbar on top, then every flyout slot as a card of
//! its tools (check box, icon, name, key), grouped by the toolbar's sections and laid out in as
//! many columns as the dialog is wide. A change goes to the preferences at once, so the real
//! toolbar follows while the dialog is open. Pixel and Vector tabs on top: each mode has its own
//! set of tools (UPSTREAM.md › Toolbar editor per mode); the Vector tab can also add any Pixel
//! tool to the Vector toolbar.

use egui::{Align2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::icons;
use crate::panels::hr_vector_toolbar::{VECTOR_SECTION_NAMES, VECTOR_SECTIONS, in_vector_set};
use crate::panels::toolbar::TOOL_SECTIONS;
use crate::state::Tool;
use crate::theme::Tokens;

/// The toolbar's divider-separated sections, named for their headings here.
const SECTION_NAMES: [&str; 5] = ["Move", "Select and Crop", "Retouch and Paint", "Draw and Type", "Navigate"];
/// Narrowest card: room for a check box, icon, the longest tool name and its key.
const CARD_MIN_W: f32 = 250.0;
const GAP: f32 = 10.0;
const ROW_H: f32 = 26.0;
/// One tool button in the preview strip.
const CELL: f32 = 28.0;

/// Whether `tool` is in `hidden` (names as `Tool::from_name` reads them: the dialog writes debug
/// names, `edit.toolbar` takes command names too).
fn is_hidden(hidden: &[String], tool: Tool) -> bool {
    hidden.iter().any(|h| Tool::from_name(h) == Some(tool))
}

fn set_shown(hidden: &mut Vec<String>, tool: Tool, shown: bool) {
    hidden.retain(|h| Tool::from_name(h) != Some(tool));
    if !shown {
        hidden.push(format!("{tool:?}"));
    }
}

/// A section of cards: its heading and its slots, each slot listing (tool, shown).
type Section = (&'static str, Vec<Vec<(Tool, bool)>>);

/// Which tab is open: the mode of the toolbar when the dialog (re)appears, then the clicked tab.
fn vector_tab(app: &PhotocraftApp, ui: &mut egui::Ui) -> bool {
    let id = egui::Id::unique("fork-toolbar-editor-tab");
    let pass = ui.ctx().cumulative_pass_nr();
    let kept = ui.ctx().data(|d| d.get_temp::<(bool, u64)>(id)).filter(|(_, last)| last.saturating_add(2) >= pass).map(|(v, _)| v);
    let mut vector = kept.unwrap_or(app.ui.tool_options.hr_vector_toolbar);
    ui.horizontal(|ui| {
        for (label, is_vector) in [("Pixel", false), ("Vector", true)] {
            if ui.add(egui::Button::selectable(vector == is_vector, tl!(label))).clicked() {
                vector = is_vector;
            }
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, (vector, pass)));
    vector
}

pub(super) fn toolbar_editor(app: &mut PhotocraftApp, ui: &mut egui::Ui, f: &mut Map<String, Value>) {
    let t = Tokens::get(ui.ctx());
    let mut hidden: Vec<String> = f.get("toolbarHidden").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    let before = hidden.clone();
    // The tool under the pointer last frame: the preview (drawn above the cards) marks its slot.
    let hover_id = egui::Id::unique("fork-toolbar-editor-hover");
    let hovered_before: Option<Tool> = ui.ctx().data(|d| d.get_temp::<usize>(hover_id)).and_then(|i| Tool::ALL.get(i).copied());

    let vector = vector_tab(app, ui);
    ui.add_space(6.0);
    let o = &app.ui.tool_options;
    let added = |tool: Tool| o.hr_vector_extra.iter().any(|n| Tool::from_name(n) == Some(tool));
    let slots_of = |section: &[&[Tool]], on: &dyn Fn(Tool) -> bool| -> Vec<Vec<(Tool, bool)>> {
        section.iter().map(|slot| slot.iter().map(|&tool| (tool, on(tool))).collect()).collect()
    };
    let mut sections: Vec<Section> = Vec::new();
    if vector {
        let on = |tool: Tool| !is_hidden(&o.hr_vector_hidden, tool);
        for (si, section) in VECTOR_SECTIONS.iter().enumerate() {
            sections.push((VECTOR_SECTION_NAMES.get(si).copied().unwrap_or("Tools"), slots_of(section, &on)));
        }
        let others: Vec<Vec<(Tool, bool)>> = TOOL_SECTIONS
            .iter()
            .flat_map(|s| s.iter())
            .map(|slot| slot.iter().copied().filter(|tool| !in_vector_set(*tool)).map(|tool| (tool, added(tool))).collect::<Vec<_>>())
            .filter(|slot| !slot.is_empty())
            .collect();
        sections.push(("More Tools", others));
    } else {
        let on = |tool: Tool| !is_hidden(&hidden, tool);
        for (si, section) in TOOL_SECTIONS.iter().enumerate() {
            sections.push((SECTION_NAMES.get(si).copied().unwrap_or("Tools"), slots_of(section, &on)));
        }
    }
    // The Vector tab's own tools count fully, its added ones only when shown.
    let mut total = 0usize;
    let mut shown = 0usize;
    for (si, (_, slots)) in sections.iter().enumerate() {
        let extra = vector && si + 1 == sections.len();
        for &(_, on) in slots.iter().flatten() {
            total += usize::from(!extra || on);
            shown += usize::from(on);
        }
    }
    let any_off = if vector { !o.hr_vector_hidden.is_empty() } else { !hidden.is_empty() };
    let mut show_all = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(tl!("Toolbar Preview")).color(t.text_dim));
        let template = "{shown} of {total} tools shown";
        let count = crate::i18n::fmt(tl!(template), &[("shown", &shown.to_string()), ("total", &total.to_string())]);
        ui.label(RichText::new(count).color(t.text_faint));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(any_off, egui::Button::new(tl!("Show All"))).clicked() {
                show_all = true;
            }
        });
    });
    ui.add_space(4.0);
    preview(ui, &t, &sections, hovered_before);
    ui.add_space(10.0);
    let hint = if vector {
        "Click a tool to show or hide it in Vector mode. More Tools adds Pixel tools to the Vector toolbar."
    } else {
        "Click a tool to show or hide it in Pixel mode. Changes apply right away."
    };
    ui.label(RichText::new(tl!(hint)).color(t.text_faint));
    ui.add_space(6.0);

    let mut hovered = None;
    let mut clicked = None;
    let max_h = (ui.ctx().content_rect().height() - 400.0).clamp(240.0, 640.0);
    egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).id_salt(("toolbar-editor", vector)).show(ui, |ui| {
        let width = ui.available_width();
        let cols = (((width + GAP) / (CARD_MIN_W + GAP)).floor() as usize).max(1);
        let card_w = ((width - GAP * (cols as f32 - 1.0)) / cols as f32).max(CARD_MIN_W.min(width));
        for (name, slots) in &sections {
            ui.label(RichText::new(tl!(name)).font(crate::theme::semibold(13.0)).color(t.text));
            ui.add_space(4.0);
            // Masonry: each slot goes to the shortest column so far.
            let mut columns: Vec<Vec<&[(Tool, bool)]>> = vec![Vec::new(); cols];
            let mut heights = vec![0usize; cols];
            for slot in slots.iter() {
                let (i, _) = heights.iter().enumerate().min_by_key(|(_, h)| **h).unwrap_or((0, &0));
                if let (Some(c), Some(h)) = (columns.get_mut(i), heights.get_mut(i)) {
                    c.push(slot);
                    *h += slot.len() + 1;
                }
            }
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for column in columns.iter().filter(|c| !c.is_empty()) {
                    ui.vertical(|ui| {
                        ui.set_width(card_w);
                        for slot in column {
                            if let Some(tool) = card(ui, &t, slot, card_w, &mut hovered) {
                                clicked = Some(tool);
                            }
                        }
                    });
                }
            });
            ui.add_space(6.0);
        }
    });
    ui.ctx().data_mut(|d| match hovered.and_then(|h| Tool::ALL.iter().position(|t| *t == h)) {
        Some(i) => {
            d.insert_temp(hover_id, i);
        }
        None => {
            d.remove::<usize>(hover_id);
        }
    });
    if vector {
        let o = &mut app.ui.tool_options;
        if show_all {
            o.hr_vector_hidden.clear();
        }
        if let Some(tool) = clicked {
            if in_vector_set(tool) {
                let off = is_hidden(&o.hr_vector_hidden, tool);
                set_shown(&mut o.hr_vector_hidden, tool, off);
            } else {
                let on = o.hr_vector_extra.iter().any(|n| Tool::from_name(n) == Some(tool));
                o.hr_vector_extra.retain(|n| Tool::from_name(n) != Some(tool));
                if !on {
                    o.hr_vector_extra.push(format!("{tool:?}"));
                }
            }
        }
    } else {
        if show_all {
            hidden.clear();
        }
        if let Some(tool) = clicked {
            let off = is_hidden(&hidden, tool);
            set_shown(&mut hidden, tool, off);
        }
    }
    if hidden != before {
        // Live, like Preferences: the toolbar follows at once. OK saves the same list again.
        let _ = app.run("prefs.set", json!({"values": {"toolbar": {"hidden": hidden}}}));
    }
    f.insert("toolbarHidden".into(), json!(hidden));
}

/// One flyout slot: a card with a row per tool. Returns the tool whose row was clicked.
fn card(ui: &mut egui::Ui, t: &Tokens, slot: &[(Tool, bool)], width: f32, hovered: &mut Option<Tool>) -> Option<Tool> {
    let mut clicked = None;
    egui::Frame::new().fill(t.card).stroke(Stroke::new(1.0, t.card_border)).corner_radius(t.radius).inner_margin(4).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let inner = (width - 10.0).max(100.0);
        for &(tool, on) in slot {
            let off = !on;
            let (rect, resp) = ui.allocate_exact_size(vec2(inner, ROW_H), Sense::click());
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect, t.radius_sm, t.hover);
                *hovered = Some(tool);
            }
            let cy = rect.center().y;
            let cb = Rect::from_min_size(pos2(rect.left() + 6.0, cy - 7.0), vec2(14.0, 14.0));
            crate::widgets::check_box(p, cb, !off, resp.hovered(), resp.is_pointer_button_down_on(), t);
            let icon = Rect::from_center_size(pos2(cb.right() + 18.0, cy), vec2(20.0, 20.0));
            icons::paint_tool(ui, icon, icons::tool_icon(tool), 18.0, if off { t.text_faint } else { t.icon });
            let p = ui.painter();
            let font = egui::TextStyle::Body.resolve(ui.style());
            p.text(pos2(icon.right() + 8.0, cy), Align2::LEFT_CENTER, tl!(tool.label()), font.clone(), if off { t.text_faint } else { t.text });
            let k = tool.key();
            if k != '\0' {
                let cap = Rect::from_center_size(pos2(rect.right() - 16.0, cy), vec2(20.0, 18.0));
                p.rect_stroke(cap, t.radius_sm, Stroke::new(1.0, if off { t.separator } else { t.field_border }), StrokeKind::Inside);
                p.text(cap.center(), Align2::CENTER_CENTER, k.to_string(), egui::FontId::proportional(11.5), if off { t.text_faint } else { t.text_dim });
            }
            if resp.clicked() {
                clicked = Some(tool);
            }
            let label = tl!(tool.label());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, !off, label));
        }
    });
    ui.add_space(GAP);
    clicked
}

/// The toolbar as it will look, laid on its side: each slot shows its first visible tool, a
/// small corner triangle when it has more, and dividers between sections. The slot of the tool
/// under the pointer in the cards below is marked.
fn preview(ui: &mut egui::Ui, t: &Tokens, sections: &[Section], hovered: Option<Tool>) {
    egui::Frame::new().fill(t.dock).stroke(Stroke::new(1.0, t.card_border)).corner_radius(t.radius).inner_margin(6).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 4.0);
            let mut any = false;
            for (_, section) in sections {
                let slots: Vec<(Vec<Tool>, Vec<Tool>)> = section
                    .iter()
                    .map(|slot| {
                        (slot.iter().map(|(tool, _)| *tool).collect::<Vec<_>>(), slot.iter().filter(|(_, on)| *on).map(|(tool, _)| *tool).collect::<Vec<_>>())
                    })
                    .filter(|(_, visible)| !visible.is_empty())
                    .collect();
                if slots.is_empty() {
                    continue;
                }
                if any {
                    let (r, _) = ui.allocate_exact_size(vec2(9.0, CELL), Sense::hover());
                    ui.painter().vline(r.center().x, (r.top() + 4.0)..=(r.bottom() - 4.0), Stroke::new(1.0, t.separator));
                }
                any = true;
                for (slot, visible) in slots {
                    let Some(&first) = visible.first() else { continue };
                    let (r, resp) = ui.allocate_exact_size(vec2(CELL, CELL), Sense::hover());
                    let marked = hovered.is_some_and(|h| slot.contains(&h));
                    let p = ui.painter();
                    if marked {
                        p.rect_filled(r, t.radius_sm, t.accent_soft);
                        p.rect_stroke(r, t.radius_sm, Stroke::new(1.0, t.accent), StrokeKind::Inside);
                    }
                    let show = hovered.filter(|h| marked && visible.contains(h)).unwrap_or(first);
                    icons::paint_tool(ui, r, icons::tool_icon(show), 18.0, if marked { t.text } else { t.icon });
                    if visible.len() > 1 {
                        let br = r.right_bottom() - vec2(3.0, 3.0);
                        let tri = vec![br, br - vec2(4.0, 0.0), br - vec2(0.0, 4.0)];
                        ui.painter().add(Shape::convex_polygon(tri, t.text_faint, Stroke::NONE));
                    }
                    let names: Vec<&str> = visible.iter().map(|tool| tl!(tool.label())).collect();
                    resp.on_hover_text(names.join("\n"));
                }
            }
            if !any {
                let (r, _) = ui.allocate_exact_size(vec2(1.0, CELL), Sense::hover());
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, tl!("No tools shown"), egui::FontId::proportional(12.0), t.text_faint);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn showing_and_hiding_reads_any_tool_name() {
        let mut hidden = vec!["sponge".to_string(), "Brush".to_string()];
        assert!(is_hidden(&hidden, Tool::Sponge));
        set_shown(&mut hidden, Tool::Sponge, true);
        assert!(!is_hidden(&hidden, Tool::Sponge));
        set_shown(&mut hidden, Tool::Move, false);
        set_shown(&mut hidden, Tool::Move, false);
        assert_eq!(hidden, vec!["Brush".to_string(), "Move".to_string()]);
    }

    fn harness(gpu: bool) -> egui_kittest::Harness<'static, PhotocraftApp> {
        let builder = egui_kittest::Harness::builder().with_size(egui::vec2(1300.0, 1000.0)).with_max_steps(64);
        let builder = if gpu { builder.wgpu() } else { builder };
        let mut h = builder.build_eframe(|cc| {
            PhotocraftApp::setup_context(&cc.egui_ctx, Default::default());
            PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default())
        });
        crate::prefs_ui::open_shortcuts(h.state_mut(), 2);
        h.run_steps(4);
        h
    }

    #[test]
    #[ignore = "fork(upstream-fixes): checks upstream UI that Photo replaced or changed on purpose (2026-12-06 audit, UPSTREAM.md › Tests)"]
    fn clicking_a_tool_hides_it_at_once() {
        use egui_kittest::kittest::Queryable;
        let mut h = harness(false);
        h.get_by_label("Move Tool").click();
        h.run_steps(3);
        assert_eq!(h.state().session.prefs().toolbar.hidden, vec!["Move".to_string()], "applied without OK");
        h.get_by_label("Move Tool").click();
        h.run_steps(3);
        assert!(h.state().session.prefs().toolbar.hidden.is_empty());
    }

    /// Opt-in picture: PHOTOCRAFT_TOOLBAR_EDITOR_SNAPSHOT=<file.png>.
    #[test]
    fn toolbar_editor_gpu_snapshot() {
        let Some(path) = std::env::var_os("PHOTOCRAFT_TOOLBAR_EDITOR_SNAPSHOT") else { return };
        let _gpu = photocraft_testkit::gpu_lock();
        let mut h = harness(true);
        h.state_mut().session.edit_prefs(|p| p.toolbar.hidden = vec!["Artboard".into(), "Count".into(), "Slice".into(), "SliceSelect".into()]);
        crate::prefs_ui::open_shortcuts(h.state_mut(), 2);
        h.run_steps(6);
        h.render().unwrap().save(path).unwrap();
    }

    #[test]
    fn every_section_has_a_heading() {
        assert_eq!(SECTION_NAMES.len(), TOOL_SECTIONS.len());
    }
}
