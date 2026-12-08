use super::layer_drag::{
    FxDrag, MaskDrag, dropped_on, effect_rows, footer_drop, fx_drag_feedback, fx_drag_key, fx_trash_drop, layer_drag_edge_scroll, layer_drop_zone,
    mask_drag_key,
};
use super::layer_row::{RowSel, layer_row};
use super::options_bar::{LAYER_PCT_W, body_text_width, pct_action, scrub_pct_label};
use super::{
    BlendMode, Layer, LayerId, PhotocraftApp, Rect, Sense, Tokens, Value, empty, icons, json, label, pos2, starts_blend_group, theme, vec2, widgets,
};

// ----------------------------------------------------------------------------- layers

/// The simple themes' single lock button. On the Background it converts the layer to a normal
/// one, as clicking the Background's lock does in Photoshop. Elsewhere it clears every lock when
/// any is set, and locks all otherwise. Toggling only "lock all" would leave the Background's
/// transparency lock (still showing as locked), and a second click would lock its pixels,
/// shutting out the Eraser and every other paint tool (#76).
/// The Basic layout's lock toggle: the active layer's state decides, and every target follows it
/// (`targets`: `{"layer": id}` or `{"layers": [ids]}`).
pub(super) fn simple_lock_toggle(background: bool, l: &Layer, targets: &Value) -> (String, Value) {
    if background {
        return ("layer.new.layerFromBackground".into(), json!({}));
    }
    let locks =
        if l.locks.any() { json!({"transparency": false, "pixels": false, "position": false, "artboard": false, "all": false}) } else { json!({"all": true}) };
    let mut p = targets.clone();
    p["locks"] = locks;
    ("layer.setProps".into(), p)
}

/// The Layers panel's blend modes: Photoshop's, plus the layer's own Paint.NET mode when it has one
/// (an imported `.pdn`), so the menu matches Photoshop's for every other layer.
pub(crate) fn blend_options(groups: bool, current: BlendMode) -> Vec<(BlendMode, &'static str)> {
    let own = Some(current).filter(|m| !m.has_psd_equivalent());
    std::iter::once(BlendMode::PassThrough).filter(|_| groups).chain(BlendMode::LAYER_MODES).chain(own).map(|m| (m, m.label())).collect()
}

/// Fit blend mode + Opacity into the available Layers-panel width (#2309).
/// Preserve the normal translated label when there is room; on a narrow dock,
/// keep the field interactive and give the dropdown the remaining width.
pub(super) fn opacity_row_layout(available: f32, label_width: f32, gap: f32) -> (f32, bool) {
    let full_right = label_width + LAYER_PCT_W + 2.0 * gap + 16.0;
    // The label shows while the blend dropdown keeps a usable width (at the default dock width
    // with an English label it does; a long translated label on a narrow dock gives way).
    let show_label = available >= full_right + 80.0;
    let reserved = LAYER_PCT_W + gap + if show_label { label_width + gap + 16.0 } else { 0.0 };
    ((available - reserved).max(40.0), show_label)
}

/// Blend mode, Opacity, the locks and Fill with no layer selected: Photoshop keeps them in place,
/// greyed out at Normal, 100% and unlocked, instead of removing them (#8880). Same layout as the
/// active layer's rows in `layers`.
fn inactive_blend_rows(ui: &mut egui::Ui, pro: bool) {
    // Each row is disabled on its own and laid out as the active layer's rows are: a disabled
    // wrapper around both added an item gap under the Fill row, which pushed the layer list down
    // in the themes whose docks keep item spacing (#9546).
    ui.horizontal(|ui| {
        ui.disable();
        let opacity_label = if pro { tl!("Opacity:") } else { tl!("Opacity") };
        let (blend_width, show_opacity_label) = opacity_row_layout(ui.available_width(), body_text_width(ui, opacity_label), ui.spacing().item_spacing.x);
        let mut m = BlendMode::Normal;
        let options = blend_options(false, m);
        widgets::dropdown_wheel_grouped(ui, "blend", tl!("Blend Mode"), &mut m, &options, blend_width, |m| starts_blend_group(*m));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut o = 100.0;
            widgets::popup_value_field(ui, opacity_label, &mut o, 0.0..=100.0, "%", LAYER_PCT_W);
            if show_opacity_label {
                scrub_pct_label(ui, opacity_label, &mut o, ui.available_width());
            }
        });
    });
    ui.add_space((theme::ROW_GAP - ui.spacing().item_spacing.y).max(0.0));
    ui.horizontal(|ui| {
        ui.disable();
        let lock_label = if pro { tl!("Lock:") } else { tl!("Lock") };
        let lang = crate::i18n::current();
        let fill_label = if pro { crate::i18n::tr_ctx(lang, "layers", "Fill:") } else { crate::i18n::tr_ctx(lang, "layers", "Fill") };
        let gap = ui.spacing().item_spacing.x;
        let icons_w = if pro { 5.0 * 20.0 + gap } else { 22.0 + gap };
        let fits = body_text_width(ui, lock_label) + icons_w + body_text_width(ui, fill_label) + LAYER_PCT_W + 2.0 * gap <= ui.available_width();
        if fits {
            label(ui, lock_label);
        }
        if pro {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (icon, tip) in [
                    ("grid-3x3", tl!("Lock transparent pixels")),
                    ("brush", tl!("Lock image pixels")),
                    ("move", tl!("Lock position")),
                    ("scan", tl!("Prevent auto-nesting in and out of Artboards and Frames")),
                    ("lock", tl!("Lock all")),
                ] {
                    icons::button(ui, icon, 20.0, false, tip);
                }
            });
        } else {
            icons::button(ui, "lock-open", 22.0, false, tl!("Lock layer"));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut f = 100.0;
            widgets::popup_value_field(ui, fill_label, &mut f, 0.0..=100.0, "%", LAYER_PCT_W);
            scrub_pct_label(ui, fill_label, &mut f, ui.available_width());
        });
    });
    ui.add_space(2.0);
}

pub(super) fn layers(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    // A new active layer opens its parent groups and is scrolled into view (#152).
    let reveal = crate::layer_reveal::track(app, ui.ctx());
    super::hr_artboards::prepare_layers(app, ui.ctx()); // fork: UPSTREAM.md › Artboards panel
    crate::input::hr_layers_delete::note_panel(ui); // fork: UPSTREAM.md › Delete layers without asking
    let Some(st) = app.session.active() else {
        empty(ui, tl!("No document"));
        return;
    };
    let doc = st.doc.clone();
    let active = st.active_layer;
    let active_layer = active.and_then(|id| doc.layer(id));
    let selection = st.selected_layers();
    let isolated = st.isolated_layers.clone();
    let mut actions: Vec<(String, Value)> = Vec::new();

    let t = Tokens::get(ui.ctx());
    app.reorder_preview_hit = false;
    if !ui.input(|i| i.pointer.primary_down()) || !app.ui.layers_panel_options.preview_on_canvas_when_reordering_layers {
        app.reorder_preview = None;
    }
    super::hr_layers_finder::migrate(app); // fork: UPSTREAM.md › Finder Layers panel
    super::hr_layers_finder::bar(app, ui, &doc); // fork: search, type chips and count, above blend/Opacity/Fill
    // Every theme draws the filter row: Filter Options › Show is in every theme's panel menu.
    if app.ui.layers_panel_options.show_filters {
        crate::layer_filter_ui::bar(app, ui);
        ui.add_space(4.0);
    }
    if let Some(l) = active_layer {
        // With several layers selected, blend mode, Opacity, Fill and the locks change every one
        // of them, as in Photoshop; the controls show the active layer's values.
        // The Background stays out of a several-layer change until Photoshop's behaviour is
        // confirmed (#5856): Opacity, Fill or a blend mode would turn it into Layer 0.
        // fork: shapes picked on the canvas with Direct Selection count as selected (UPSTREAM.md ›
        // Fill and stroke chips).
        let mut selection = selection.clone();
        for id in crate::hr_shape_paint::direct_picks(app) {
            if !selection.contains(&id) {
                selection.push(id);
            }
        }
        let ids: Vec<LayerId> = if selection.len() > 1 && selection.contains(&l.id) {
            selection.iter().copied().filter(|id| *id == l.id || !doc.layer(*id).is_some_and(|x| crate::doc_props_ui::is_background(&doc, x))).collect()
        } else {
            vec![l.id]
        };
        let targets = if ids.len() > 1 { json!({"layers": ids.iter().map(|id| id.0).collect::<Vec<_>>()}) } else { json!({"layer": l.id.0}) };
        // Photoshop greys blend mode, Opacity and Fill for the Background layer. (With the
        // Background among several selected, what Photoshop does awaits a check: #5856.)
        let bg = crate::doc_props_ui::is_background(&doc, l);
        // Pass Through is a group's mode: offered only when every target is a group.
        let all_groups = ids.iter().all(|id| doc.layer(*id).is_some_and(|x| x.is_group()));
        // fork: blend mode on its own row, Opacity and Fill side by side under it, no Lock row
        // (every layer row has its lock; UPSTREAM.md › Layers panel header).
        if !t.pro {
            fork_header(app, ui, (l, &ids, &targets), (bg, all_groups), &mut actions);
        } else {
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!bg, |ui| {
                    let mut m = l.blend;
                    // Reserve space for the numeric field first. On a narrow dock, hide the
                    // redundant visible Opacity label rather than force the dropdown beyond
                    // the panel's right edge (#2309). The numeric field keeps its name.
                    let opacity_label = if t.pro { tl!("Opacity:") } else { tl!("Opacity") };
                    let (blend_width, show_opacity_label) =
                        opacity_row_layout(ui.available_width(), body_text_width(ui, opacity_label), ui.spacing().item_spacing.x);
                    let (chosen, hovered) =
                        widgets::dropdown_wheel_grouped(ui, "blend", tl!("Blend Mode"), &mut m, &blend_options(all_groups, l.blend), blend_width, |m| {
                            starts_blend_group(*m)
                        });
                    // One step per choice: a click, an arrow key or each wheel notch (#1747).
                    for m in &chosen {
                        let mut p = targets.clone();
                        p["blend"] = json!(m.label());
                        actions.push(("layer.setProps".into(), p));
                    }
                    // Hovering a mode previews it on the canvas (#970).
                    crate::blend_preview::hover(app, &ids, hovered.filter(|_| chosen.is_empty()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut o = l.opacity * 100.0;
                        let field = widgets::popup_value_field(ui, opacity_label, &mut o, 0.0..=100.0, "%", LAYER_PCT_W);
                        // On a narrow dock the (scrubby) label yields its room to the controls (#2309).
                        let scrub = if show_opacity_label {
                            scrub_pct_label(ui, opacity_label, &mut o, ui.available_width())
                        } else {
                            widgets::PopupFieldResponse::default()
                        };
                        if field.changed || scrub.changed {
                            actions.push(pct_action(&targets, "opacity", o, scrub.drag.or(field.drag)));
                        }
                    });
                });
            });
            // Docks zero the item spacing: keep the Opacity and Fill fields apart (#155).
            ui.add_space((theme::ROW_GAP - ui.spacing().item_spacing.y).max(0.0));
            ui.horizontal(|ui| {
                let lock_label = if t.pro { tl!("Lock:") } else { tl!("Lock") };
                // Layer fill opacity (≠ Edit › Fill / path fill → Tô).
                let lang = crate::i18n::current();
                let fill_label = if t.pro { crate::i18n::tr_ctx(lang, "layers", "Fill:") } else { crate::i18n::tr_ctx(lang, "layers", "Fill") };
                // In a narrow panel with long translated labels, drop the "Lock:" text (the icons keep
                // their tooltips) rather than let the Fill label run over the lock icons.
                let gap = ui.spacing().item_spacing.x;
                let icons_w = if t.pro { 5.0 * 20.0 + gap } else { 22.0 + gap };
                let fits = body_text_width(ui, lock_label) + icons_w + body_text_width(ui, fill_label) + LAYER_PCT_W + 2.0 * gap <= ui.available_width();
                if fits {
                    label(ui, lock_label);
                }
                if t.pro {
                    // The lock icons touch, but only they: the Fill label keeps the same gap before its
                    // field as Opacity's, so both stack in one right-aligned column (#2085).
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let lk = l.locks;
                        for (key, icon, tip, on) in [
                            ("transparency", "grid-3x3", tl!("Lock transparent pixels"), lk.transparency),
                            ("pixels", "brush", tl!("Lock image pixels"), lk.pixels),
                            ("position", "move", tl!("Lock position"), lk.position),
                            ("artboard", "scan", tl!("Prevent auto-nesting in and out of Artboards and Frames"), lk.artboard),
                            ("all", "lock", tl!("Lock all"), lk.all),
                        ] {
                            // Lock Image Pixels includes Lock Transparent Pixels, which waits for it (#4892).
                            let enabled = key != "transparency" || !lk.pixels;
                            if ui.add_enabled_ui(enabled, |ui| icons::button(ui, icon, 20.0, on, tip)).inner.clicked() {
                                let mut p = targets.clone();
                                p["locks"] = json!({ key: !on });
                                actions.push(("layer.setProps".into(), p));
                            }
                        }
                    });
                }
                if !t.pro {
                    let locked = l.locks.any();
                    if icons::button(ui, if locked { "lock" } else { "lock-open" }, 22.0, locked, tl!("Lock layer")).clicked() {
                        actions.push(simple_lock_toggle(crate::doc_props_ui::is_background(&doc, l), l, &targets));
                    }
                }
                ui.add_enabled_ui(!bg, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut f = l.fill_opacity * 100.0;
                        let field = widgets::popup_value_field(ui, fill_label, &mut f, 0.0..=100.0, "%", LAYER_PCT_W);
                        let scrub = scrub_pct_label(ui, fill_label, &mut f, ui.available_width());
                        if field.changed || scrub.changed {
                            actions.push(pct_action(&targets, "fill", f, scrub.drag.or(field.drag)));
                        }
                    })
                });
            });
            ui.add_space(2.0);
        }
    } else {
        fork_inactive_header(app, ui, t.pro); // fork: Photo's header, or upstream's
    }

    // Top of the stack first, groups above their contents, closed groups' contents hidden (#126).
    let rows = crate::layer_tree_ui::panel_rows(app, &doc);
    let rows = super::hr_layers_finder::rows(app, &doc, rows); // fork: UPSTREAM.md › Finder Layers panel
    // fork: shapes a live Symmetry or Offset Path draws are the effect's output, not layers of
    // their own: only the shapes drawn by hand show (UPSTREAM.md › Live Symmetry and Offset Path).
    let rows: Vec<_> = rows.into_iter().filter(|(_, l)| !photocraft_engine::cmd::hr_vector_fx::is_generated(l)).collect();
    // fork: only the active artboard's layers, under a line naming it (UPSTREAM.md › Artboards panel).
    let rows = super::hr_artboards::scope_rows(app, ui.ctx(), rows);
    super::hr_artboards::layers_header(app, ui);
    let ctx = ui.ctx().clone();
    let footer = widgets::footer_height(ui) + ui.spacing().item_spacing.y;
    let fill = ui.available_height() > footer + 60.0;
    // fork: a short panel keeps its footer in view too; the rows scroll (UPSTREAM.md › Footer buttons fit narrow panels).
    let rows_h = if fill {
        ui.available_height() - footer
    } else if ui.available_height().is_finite() {
        (ui.available_height() - footer).max(24.0)
    } else {
        f32::INFINITY
    };
    egui::ScrollArea::vertical()
        // Keep each document's position independent, even when tab indices change (#5522).
        .id_salt(("layer-rows", doc.id.0))
        .max_height(rows_h)
        .min_scrolled_height(if fill { rows_h } else { 0.0 })
        .auto_shrink([false, !fill])
        .show(ui, |ui| {
            // fork: no gap between rows, so each row's divider meets the next row and the eye
            // column's line runs on unbroken (the gap also put more room above a row than below).
            ui.spacing_mut().item_spacing.y = 0.0;
            // The drag keys are set only by actual layer-row and fx drags, not clicks or
            // ordinary scrolling. The ScrollArea applies this to its own content.
            // An fx drag that never saw its release (the panel was hidden) must not outlive the button.
            if !ctx.input(|i| i.pointer.primary_down() || i.pointer.any_released()) {
                ctx.data_mut(|d| d.remove::<FxDrag>(fx_drag_key()));
                ctx.data_mut(|d| d.remove::<MaskDrag>(mask_drag_key()));
                ctx.data_mut(|d| d.remove::<crate::smart_ui::FilterDrag>(crate::smart_ui::drag_key()));
            }
            let held = ctx.data(|d| {
                d.get_temp::<u64>(egui::Id::unique("layer-drag")).is_some()
                    || d.get_temp::<FxDrag>(fx_drag_key()).is_some()
                    || d.get_temp::<MaskDrag>(mask_drag_key()).is_some()
                    || d.get_temp::<crate::smart_ui::FilterDrag>(crate::smart_ui::drag_key()).is_some()
            });
            let dragging = held && ctx.input(|i| i.pointer.primary_down());
            let pointer = ctx.input(|i| i.pointer.interact_pos());
            let delta = layer_drag_edge_scroll(pointer, ui.clip_rect(), dragging, ctx.input(|i| i.stable_dt));
            if delta != 0.0 {
                ui.scroll_with_delta(vec2(0.0, delta));
                ctx.request_repaint();
            }
            let filter = crate::layer_filter_ui::Filter::with_selection(app, &doc, &selection);
            let fx_collapsed = app.session.active().map(|d| d.fx_collapsed.clone()).unwrap_or_default();
            crate::layer_row_ui::begin(ui.ctx());
            // The drawn rows, top to bottom (#1721): the space between them and below the last
            // one is a drop zone too.
            let mut drawn: Vec<(LayerId, Rect)> = Vec::new();
            // fork: shy layers fold into a line in the Standard view (UPSTREAM.md › Shy layers).
            let shy = super::hr_layers_controls::shy_rows(app, &rows);
            let controls = super::hr_layers_controls::on(app);
            let mut shy_open = false;
            for (i, &(depth, l)) in rows.iter().enumerate() {
                if shy.get(i).copied().unwrap_or(false) {
                    if i == 0 || !shy.get(i - 1).copied().unwrap_or(false) {
                        let n = rows.iter().skip(i).zip(shy.iter().skip(i)).take_while(|(_, s)| **s).filter(|((_, x), _)| x.hr_shy).count();
                        shy_open = super::hr_layers_controls::shy_line(ui, l.id.0, n);
                    }
                    if !shy_open {
                        continue;
                    }
                }
                // Select › Isolate Layers.
                if !photocraft_engine::select_extra_cmds::isolation_shows(&doc, &isolated, l.id) {
                    continue;
                }
                if !filter.shows(l) {
                    continue;
                }
                let row = RowSel { selected: selection.contains(&l.id), primary: active == Some(l.id), multi: selection.len() > 1 };
                let top = ui.cursor().top();
                let row_rect = layer_row(app, &ctx, ui, &doc, l, depth, row, &mut actions);
                drawn.push((l.id, row_rect));
                if reveal == Some(l.id) {
                    crate::layer_reveal::scroll_to_row(ui, top);
                }
                // fork: folded effects keep their "Effects" row, with a count (UPSTREAM.md › Folded
                // effects keep their Effects row).
                let folded = fx_collapsed.contains(&l.id);
                // fork: the Controls view shows no effects lists (UPSTREAM.md › Shy layers).
                if !controls && !l.effects.items.is_empty() {
                    effect_rows(app, ui, l, depth, folded, &mut actions);
                }
                if !controls {
                    crate::smart_ui::filter_rows(app, ui, &doc, l, depth, folded, &mut actions);
                }
            }
            // The bottom of everything drawn: the last layer's effect and Smart Filter rows sit
            // under its own row (#8764).
            let rows_bottom = ui.min_rect().bottom();
            // #1721: the list takes drops everywhere, not only on a row (Photoshop): the space
            // between two rows lands above the lower one, the empty space below the bottom-most
            // row below it. Both copy with ⌥ held, move without.
            for w in drawn.windows(2) {
                let gap = Rect::from_min_max(pos2(w[0].1.left(), w[0].1.bottom()), pos2(w[0].1.right(), w[1].1.top()));
                layer_drop_zone(app, &ctx, ui, gap, (w[1].0, w[1].1), "above", &mut actions);
            }
            if let Some(&(last, last_rect)) = drawn.last() {
                let below = Rect::from_min_max(pos2(last_rect.left(), last_rect.bottom()), pos2(last_rect.right(), ui.clip_rect().bottom()));
                layer_drop_zone(app, &ctx, ui, below, (last, last_rect), "below", &mut actions);
                // A click on that empty space deselects every layer, as in Photoshop (#8100). It
                // starts under the last layer's sub-rows, which take their own clicks.
                let empty = Rect::from_min_max(pos2(below.left(), rows_bottom), below.max);
                if empty.height() > 0.0 {
                    let response = ui.interact(empty, ui.scope_id().with("layers-empty-space"), Sense::click());
                    if response.clicked() && !selection.is_empty() {
                        actions.push(("select.deselectLayers".into(), json!({})));
                    }
                    // A right-click there opens the thumbnail size and clipping choices (#11404).
                    response.context_menu(|ui| super::layers_empty_menu::show_empty(app, ui, &mut actions)); // fork
                }
            } else {
                // No row drawn (a filter that matches no layer): the whole list is empty space,
                // and its right-click opens the same menu.
                let empty = Rect::from_min_max(pos2(ui.max_rect().left(), rows_bottom), pos2(ui.max_rect().right(), ui.clip_rect().bottom()));
                if empty.height() > 0.0 && empty.width() > 0.0 {
                    let response = ui.interact(empty, ui.scope_id().with("layers-empty-space"), Sense::click());
                    response.context_menu(|ui| super::layers_empty_menu::show_empty(app, ui, &mut actions)); // fork
                }
            }
            // Tab / ⇧Tab in a rename: rename the layer below / above next, as in Photoshop. The
            // Background isn't renamed in place (double-clicking it converts it), so it ends there.
            if let Some((from, up)) = crate::layer_row_ui::take_next_rename(ui.ctx())
                && let Some(at) = drawn.iter().position(|(id, _)| id.0 == from)
                && let Some(&(next, _)) = if up { at.checked_sub(1).and_then(|i| drawn.get(i)) } else { drawn.get(at + 1) }
                && let Some(l) = doc.layer(next).filter(|l| !crate::doc_props_ui::is_background(&doc, l))
                && let Some(done) = crate::layer_row_ui::start_rename(ui.ctx(), next.0, &l.name)
            {
                actions.push(done);
            }
            // ⌥-click the line between two layers: clip / release the upper one (#967).
            crate::clip_line_ui::show(ui, &doc, &mut actions);
            // A rename whose row is gone (deleted, filtered out, inside a closed group) ends,
            // committed: nothing else could commit or cancel it.
            if let Some(layer) = crate::layer_row_ui::renaming(ui.ctx())
                && !crate::layer_row_ui::recorded(ui.ctx()).iter().any(|r| r.layer == layer)
                && let Some(done) = crate::layer_row_ui::end_rename(ui.ctx(), true)
            {
                actions.push(done);
            }
            // Likewise a selected smart filter whose row is gone.
            crate::smart_ui::forget_hidden(ui.ctx(), doc.id);
        });
    // Leaving the list or hovering an invalid target immediately cancels the temporary
    // image. The release still uses the actual command, not the preview snapshot.
    if !app.reorder_preview_hit {
        app.reorder_preview = None;
    }
    // A layer being dragged can also be dropped on the footer's Delete, New Layer and Group
    // buttons (#736); read the drag before it ends.
    let footer_drag = ctx.data(|d| d.get_temp::<u64>(egui::Id::unique("layer-drag"))).map(|id| {
        let in_selection = selection.iter().any(|s| s.0 == id);
        (id, in_selection)
    });
    // An effect row can be dropped on Delete too (#3102), and a mask's thumbnail (#3113, #3119).
    let fx_footer_drag = ctx.data(|d| d.get_temp::<FxDrag>(fx_drag_key()));
    fx_drag_feedback(&ctx, &doc);
    // And a smart filter's row (#4271).
    let filter_footer_drag = ctx.data(|d| d.get_temp::<crate::smart_ui::FilterDrag>(crate::smart_ui::drag_key()));
    crate::smart_ui::drag_feedback(&ctx, &doc);
    let mask_footer_drag = ctx.data(|d| d.get_temp::<MaskDrag>(mask_drag_key()));
    mask_ghost_and_drag_end(&ctx, mask_footer_drag); // fork: split out (clippy cognitive_complexity)
    widgets::panel_footer(ui, |ui| {
        // fork: the buttons shrink to fit a narrow panel; Delete, New Layer and Group sit on the
        // right and stay in view longest (UPSTREAM.md › Footer buttons fit narrow panels).
        let bs = hr_footer_button_size(ui.available_width());
        let active_layer = active.and_then(|id| doc.layer(id));
        let (delete, label) = if app.ui.vector_mask_target && active_layer.is_some_and(|l| l.vector_mask.is_some()) {
            ("layer.vectorMask.delete", "Delete Vector Mask")
        } else if app.ui.mask_target && active_layer.is_some_and(|l| l.mask.is_some()) {
            ("layer.layerMask.delete", "Delete Layer Mask")
        } else {
            ("layer.delete", "Delete layer")
        };
        let trash = icons::button(ui, icons::FOOTER_DELETE, bs, false, tl!(label));
        // A selected smart filter row is what Delete removes, as in Photoshop (#4751).
        let picked_filter = crate::smart_ui::selected(&ctx, &doc, active);
        if trash.clicked()
            && let Some(picked) = picked_filter
        {
            actions.push(crate::smart_ui::trash_action(picked));
            crate::smart_ui::deselect(&ctx, doc.id);
        } else if trash.clicked() {
            // fork: never asks; Undo brings the layer back (UPSTREAM.md › Delete layers without asking).
            actions.push((delete.into(), json!({})));
        }
        actions.extend(footer_drop(ui, &trash, footer_drag, "layer.delete"));
        actions.extend(fx_trash_drop(ui, &trash, fx_footer_drag));
        if let Some(drag) = filter_footer_drag
            && dropped_on(ui, &trash)
        {
            actions.push(crate::smart_ui::trash_action(drag));
        }
        // Photoshop asks "Apply mask to layer before removing?" or "Delete the vector mask?"
        // (`mask_trash_prompt`).
        if let Some(drag) = mask_footer_drag
            && dropped_on(ui, &trash)
        {
            actions.extend(crate::hr_mask_kit::trash_action(&doc, drag)); // fork: any mask
        }
        // A click follows the selected thumbnail; name that action for screen readers even
        // though dropping a whole layer row onto the same button always deletes the layer.
        trash.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tl!(label)));
        let new_layer = icons::button(ui, icons::FOOTER_NEW, bs, false, &crate::shortcuts::tip_label(app, "Create a new layer", "layer.new.layer"));
        if new_layer.clicked() {
            // A click makes the layer above the selection; ⌥-click asks first (the New Layer
            // dialog) and ⌘/Ctrl-click adds it below, as in Photoshop.
            let (alt, below) = ui.input(|i| (i.modifiers.alt, i.modifiers.command));
            let params = if alt {
                Value::Null
            } else if below {
                json!({"position": "below"})
            } else {
                json!({})
            };
            actions.push(("layer.new.layer".into(), params));
        }
        actions.extend(footer_drop(ui, &new_layer, footer_drag, "layer.duplicate"));
        let group = icons::button(ui, icons::FOOTER_NEW_GROUP, bs, false, tl!("Create a new group"));
        if group.clicked() {
            // Like Photoshop CC 2014 and later, a click with two or more layers selected puts them
            // in the new group (Layer › Group Layers); with one layer or none it adds an empty
            // group above the active layer. Shift-click, the older way, groups the selection too
            // (#2561). ⌥-click asks first in the New Group dialog, ⌘-click adds an empty group
            // below the active layer.
            let m = ui.input(|i| i.modifiers);
            let groups = (m.shift || selection.len() > 1) && active_layer.is_some();
            if m.alt {
                // Null params go through the menu path, which opens the dialog.
                let cmd = if groups { crate::new_group_ui::FROM_LAYERS } else { crate::new_group_ui::NEW_GROUP };
                actions.push((cmd.into(), Value::Null));
            } else if m.command {
                actions.push(("layer.new.group".into(), json!({"position": "below"})));
            } else {
                let cmd = if groups { "layer.groupLayers" } else { "layer.new.group" };
                actions.push((cmd.into(), json!({})));
            }
        }
        actions.extend(footer_drop(ui, &group, footer_drag, "layer.groupLayers"));
        let adj = footer_menu_button(ui, "adjustment-layer", bs, tl!("Create new fill or adjustment layer"));
        // Opens on the press like Photoshop's: drag onto an item and release to choose it (#2071).
        crate::press_menu::show(&adj, |ui, menu| {
            ui.set_min_width(190.0);
            fork_effect_layer_item(ui, menu, &mut actions); // fork: UPSTREAM.md › Effect layers
            ui.separator();
            for c in photocraft_engine::command_specs().iter().filter(|c| c.id.starts_with("layer.newAdjustmentLayer.")) {
                if menu.item(ui, tl!(c.label).trim_end_matches('…')) {
                    actions.push((c.id.into(), json!({})));
                }
            }
            ui.separator();
            if menu.item(ui, tl!("Solid Color…")) {
                actions.push(("layer.newFillLayer.solidColor".into(), json!({})));
            }
            if menu.item(ui, tl!("Gradient…")) {
                actions.push(("layer.newFillLayer.gradient".into(), json!({})));
            }
            if menu.item(ui, tl!("Pattern…")) {
                actions.push(("layer.newFillLayer.pattern".into(), json!({})));
            }
        });
        // Like Photoshop the button never replaces a mask (#2075): with a layer mask it adds a
        // vector mask, and with both it is greyed.
        let alt = ui.input(|i| i.modifiers.alt);
        let mask_cmd = crate::layer_menu_ui::mask_button_command(active_layer, doc.selection.is_some(), alt);
        let mask_tip = if active_layer.is_some_and(|l| l.mask.is_some()) {
            tl!("Add vector mask").to_string()
        } else {
            crate::i18n::fmt(tl!("Add a mask  (from the selection; {key} inverts)"), &[("key", &crate::shortcuts::pretty("Alt"))])
        };
        let mask_btn = ui.add_enabled_ui(mask_cmd.is_some(), |ui| icons::button(ui, "layer-mask", bs, false, &mask_tip)).inner;
        mask_btn.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &mask_tip));
        if mask_btn.clicked()
            && let Some(cmd) = mask_cmd
        {
            // A path selected in the Paths panel becomes the vector mask, as in Photoshop (#4728);
            // Alt still inverts it.
            match crate::vector_ui::selected_document_path(app).filter(|_| cmd.starts_with("layer.vectorMask.")) {
                Some(name) => actions.push(("layer.vectorMask.currentPath".into(), json!({"name": name, "hide": alt}))),
                None => actions.push((cmd.into(), json!({}))),
            }
        }
        // fork: vector effects are added from the Effects menu's Vector Effects tab (UPSTREAM.md › Effects menu tabs).
        let fx = fx_button(ui, bs, tl!("Add an effect"));
        // fork: each item adds a new effect and opens only its settings (UPSTREAM.md › Live Effects).
        crate::press_menu::show(&fx, |ui, menu| crate::layer_style::add_effect_menu(app, ui, menu, None));
        // Photoshop's footer starts with Link Layers (enabled with two or more layers selected).
        let can_link = app.session.is_enabled("layer.linkLayers");
        if ui.add_enabled_ui(can_link, |ui| icons::button(ui, "link-2", bs, false, tl!("Link layers"))).inner.clicked() {
            actions.push(("layer.linkLayers".into(), json!({})));
        }
    });
    for (id, p) in actions {
        // A row click commits even when it selects the layer already being edited (#5584).
        // Finish before selection changes so the existing type session keeps its own target.
        if id == "layer.select" && app.ui.text_edit.is_some() {
            crate::type_tool::commit(app);
        }
        if id == "ui.maskTarget" {
            app.end_filter_mask_view();
            app.ui.mask_target = p.as_bool().unwrap_or(false);
            app.ui.vector_mask_target = false;
            app.ui.filter_mask_target = None;
            if app.ui.mask_target {
                app.target_mask_over_colour_rows();
            }
            app.sync_mask_targets();
            continue;
        }
        if id == "ui.vectorMaskTarget" {
            app.end_filter_mask_view();
            app.ui.vector_mask_target = p.as_bool().unwrap_or(false);
            app.ui.mask_target = false;
            app.ui.filter_mask_target = None;
            app.sync_mask_targets();
            continue;
        }
        if id == "ui.filterMaskTarget" {
            // fork: the Effects mask itself, not one effect's own (UPSTREAM.md › One mask behaviour everywhere).
            if let Some(layer) = p.as_u64() {
                photocraft_engine::fx_layer_cmds::set_stage_mask_target(LayerId(layer), None);
            }
            app.select_filter_mask_target(p.as_u64());
            continue;
        }
        // fork: an effect mask's "Apply Filter to Mask": the filter edits the targeted mask
        // (UPSTREAM.md › Live Effects).
        if id == "ui.hrMaskFilter" {
            let Some(cmd) = p.get("command").and_then(Value::as_str) else { continue };
            let ctx = ui.ctx().clone();
            if let Err(e) = crate::app::targets::filter_on_mask(|| crate::menus::invoke(app, &ctx, cmd, Value::Null)) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            continue;
        }
        // fork: a layer row's click goes back to the layer's properties; an effect row's click
        // selects its layer and shows that effect in Properties (UPSTREAM.md › Live Effects).
        if id == "layer.select" {
            crate::panels::hr_fx_props::clear(ui.ctx());
        }
        if id == "ui.hrFxSelect" {
            let (Some(layer), Some(index)) = (p.get("layer").and_then(Value::as_u64), p.get("index").and_then(Value::as_u64)) else { continue };
            let active = app.session.active().is_some_and(|s| s.active_layer == Some(LayerId(layer)));
            if !active {
                let _ = app.run("layer.select", json!({"layer": layer}));
            }
            let ctx = ui.ctx().clone();
            crate::panels::hr_fx_props::reveal(app, &ctx, LayerId(layer), index as usize);
            continue;
        }
        if matches!(id.as_str(), "ui.hrFilterSelect" | "ui.hrStageMask" | "ui.hrFilterOverlay") {
            let (Some(layer), Some(index)) = (p.get("layer").and_then(Value::as_u64), p.get("index").and_then(Value::as_u64)) else { continue };
            let active = app.session.active().is_some_and(|s| s.active_layer == Some(LayerId(layer)));
            if !active {
                let _ = app.run("layer.select", json!({"layer": layer}));
            }
            let ctx = ui.ctx().clone();
            crate::panels::hr_fx_props::reveal_filter(app, &ctx, LayerId(layer), index as usize);
            match id.as_str() {
                // The effect's own mask: painting goes there.
                "ui.hrStageMask" => {
                    photocraft_engine::fx_layer_cmds::set_stage_mask_target(LayerId(layer), p.get("stage").and_then(Value::as_u64));
                    app.select_filter_mask_target(Some(layer));
                }
                "ui.hrFilterOverlay" => crate::panels::hr_fx_props::open_overlay(app, &ctx, LayerId(layer), index as usize),
                // The effect's name: painting goes back to the layer's pixels.
                _ => {
                    if photocraft_engine::fx_layer_cmds::stage_mask_target(LayerId(layer)).is_some() {
                        photocraft_engine::fx_layer_cmds::set_stage_mask_target(LayerId(layer), None);
                        app.select_filter_mask_target(None);
                    }
                }
            }
            continue;
        }
        // Double-clicking a mask thumbnail opens its settings: show Properties.
        if id == "ui.properties" {
            app.ui.panels.properties = true;
            app.ui.dock_tabs.properties = 0;
            app.ui.dock.collapsed.retain(|g| *g != crate::dock::Group::Properties);
            continue;
        }
        if id == "layer.smartObjects.convertToSmartObject" {
            crate::hr_smart_fx_prompt::anchor_at_pointer(ui.ctx()); // fork: the prompt opens at the pointer
        }
        if p.is_null() || id == "layer.newFillLayer.solidColor" || id == photocraft_engine::pattern_fill_cmds::CREATE {
            // Context-menu items and the Layers footer's Solid Color… and Pattern… actions behave
            // like their menu-bar twins: a new Solid Color fill opens its picker, a new Pattern
            // fill the Pattern Fill dialog.
            let ctx = ui.ctx().clone();
            let params = if p.is_null() { json!({}) } else { p };
            if let Err(e) = crate::menus::invoke(app, &ctx, &id, params) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            continue;
        }
        let _ = app.run(&id, p);
    }
}

pub(super) fn footer_label(command: &str) -> &'static str {
    match command {
        "layer.delete" => tl!("Delete layer"),
        "layer.duplicate" => tl!("Create a new layer"),
        _ => tl!("Create a new group"),
    }
}

/// The small down-arrow makes it clear that the footer icon expands into a menu.
fn footer_menu_arrow(ui: &egui::Ui, rect: Rect) {
    let t = Tokens::get(ui.ctx());
    let arrow = Rect::from_min_size(rect.right_bottom() - vec2(11.0, 10.0), vec2(9.0, 9.0));
    icons::paint(ui, arrow, "chevron-down", 8.0, t.text_dim);
}

/// fork: the Layers footer's button size for a bar `width` wide: 26 pt when all eight fit,
/// smaller down to 16 pt in a narrow panel.
fn hr_footer_button_size(width: f32) -> f32 {
    const BUTTONS: f32 = 8.0;
    ((width - (BUTTONS - 1.0) * 2.0) / BUTTONS).floor().clamp(16.0, icons::FOOTER_SIZE)
}

fn footer_menu_button(ui: &mut egui::Ui, icon: &str, size: f32, tip: &str) -> egui::Response {
    let response = icons::button(ui, icon, size, false, tip);
    // Named for screen readers (and tests) after its tooltip.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    footer_menu_arrow(ui, response.rect);
    response
}

/// Photoshop's italic "fx" footer button (no icon-font equivalent).
pub(crate) fn fx_button(ui: &mut egui::Ui, size: f32, tip: &str) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, t.radius_sm, t.hover);
    }
    let mut job = egui::text::LayoutJob::default();
    job.append("fx", 0.0, egui::TextFormat { font_id: egui::FontId::proportional(15.0), color: t.icon, italics: true, ..Default::default() });
    let g = ui.painter().layout_job(job);
    ui.painter().galley(r.center() - g.size() / 2.0, g, t.icon);
    footer_menu_arrow(ui, r);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    resp.on_hover_text(tip)
}

pub(super) fn channels(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    crate::channels_panel::show(app, ui);
}

fn fork_header(
    app: &mut PhotocraftApp,
    ui: &mut egui::Ui,
    (l, ids, targets): (&photocraft_doc::Layer, &[LayerId], &Value),
    (bg, all_groups): (bool, bool),
    actions: &mut Vec<(String, Value)>,
) {
    crate::panels::hr_anim::set_row_tag(ui.ctx(), crate::panels::hr_anim::field_tag(app, l.id, photocraft_doc::hr_anim::HrProp::Opacity)); // fork: Animation mode
    let hovered = hr_grid_row(app, ui, |ui, cols| {
        fork_one_row(ui, cols, !bg, (l.blend, all_groups), (l.opacity * 100.0, l.fill_opacity * 100.0), Some(targets), actions)
    });
    crate::blend_preview::hover(app, ids, hovered);
    ui.add_space(2.0);
}
/// A dragged mask's ghost under the pointer, and the end of every panel drag once the button is
/// released (after every row has had a chance to accept the drop). Part of [`layers`].
fn mask_ghost_and_drag_end(ctx: &egui::Context, mask_footer_drag: Option<MaskDrag>) {
    if mask_footer_drag.is_some() {
        crate::hr_mask_kit::drag_feedback(ctx); // fork: any mask, ⌥ shows the copy cursor
    }
    // End any layer drag after every row has had a chance to accept the drop.
    if ctx.input(|i| i.pointer.any_released()) {
        ctx.data_mut(|d| d.remove::<u64>(egui::Id::unique("layer-drag")));
        ctx.data_mut(|d| d.remove::<FxDrag>(fx_drag_key()));
        ctx.data_mut(|d| d.remove::<MaskDrag>(mask_drag_key()));
        ctx.data_mut(|d| d.remove::<crate::smart_ui::FilterDrag>(crate::smart_ui::drag_key()));
    }
}

/// fork: After Effects-style effect layer at the top of the adjustment menu.
fn fork_effect_layer_item(ui: &mut egui::Ui, menu: &crate::press_menu::PressMenu, actions: &mut Vec<(String, Value)>) {
    if menu.item(ui, "Adjustment Layer") {
        actions.push((photocraft_engine::fx_layer_cmds::NEW.into(), json!({})));
    }
}

fn fork_inactive_header(app: &mut PhotocraftApp, ui: &mut egui::Ui, pro: bool) {
    if pro {
        inactive_blend_rows(ui, pro);
        return;
    }
    hr_grid_row(app, ui, |ui, cols| fork_one_row(ui, cols, false, (BlendMode::Normal, false), (100.0, 100.0), None, &mut Vec::new()));
    ui.add_space(2.0);
}

/// fork: gap between the columns of the Layers header grid (UPSTREAM.md › Layers header grid).
pub(super) const HR_GRID_GAP: f32 = 6.0;
/// fork: side of the square buttons in the header grid's right column (fold, All Artboards).
pub(super) const HR_GRID_BTN: f32 = crate::widgets::TEXT_FIELD_H;

/// fork: the Layers header's column grid, shared by the Finder line (search, type, count, fold)
/// and the blend line (blend mode, Opacity, Fill, All Artboards), so both lines have the same left
/// and right edges, the search field ends where the blend menu ends, and the square buttons stack
/// in one right-hand column at any panel width.
pub(super) struct HrHeaderCols {
    /// Width of the first column: the search field and the blend mode menu.
    pub lead: f32,
    /// Whether the Opacity and Fill labels fit (they give way first on a narrow panel).
    pub show_labels: bool,
    /// Width of the Opacity and Fill labels when shown.
    pub labels: (f32, f32),
}

pub(super) fn hr_header_cols(ui: &egui::Ui, full: f32) -> HrHeaderCols {
    let fill_label = crate::i18n::tr_ctx(crate::i18n::current(), "layers", "Fill");
    let labels = (body_text_width(ui, tl!("Opacity")) + 2.0, body_text_width(ui, fill_label) + 2.0);
    let fixed = 2.0 * LAYER_PCT_W + 3.0 * HR_GRID_GAP + HR_GRID_BTN;
    let show_labels = full - fixed - labels.0 - labels.1 >= 90.0;
    let lead = (full - fixed - if show_labels { labels.0 + labels.1 } else { 0.0 }).max(56.0);
    HrHeaderCols { lead, show_labels, labels }
}

/// fork: blend mode, Opacity and Fill on one line (UPSTREAM.md › Finder Layers panel), in the
/// header grid's columns. Queues the changes for `targets` and returns the blend mode hovered in
/// the open menu, for the canvas preview.
fn fork_one_row(
    ui: &mut egui::Ui,
    cols: &HrHeaderCols,
    enabled: bool,
    (mode, groups): (BlendMode, bool),
    (opacity, fill): (f32, f32),
    targets: Option<&Value>,
    actions: &mut Vec<(String, Value)>,
) -> Option<BlendMode> {
    let opacity_label = tl!("Opacity");
    let fill_label = crate::i18n::tr_ctx(crate::i18n::current(), "layers", "Fill");
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut m = mode;
            let (chosen, hovered) =
                widgets::dropdown_wheel_grouped(ui, "blend", tl!("Blend Mode"), &mut m, &blend_options(groups, mode), cols.lead, |m| starts_blend_group(*m));
            ui.add_space(HR_GRID_GAP);
            let mut o = opacity;
            let so = if cols.show_labels { scrub_pct_label(ui, opacity_label, &mut o, cols.labels.0) } else { widgets::PopupFieldResponse::default() };
            crate::panels::hr_anim::use_row_tag(ui); // fork: Animation mode
            let fo = widgets::popup_value_field(ui, opacity_label, &mut o, 0.0..=100.0, "%", LAYER_PCT_W);
            ui.add_space(HR_GRID_GAP);
            let mut f = fill;
            let sf = if cols.show_labels { scrub_pct_label(ui, fill_label, &mut f, cols.labels.1) } else { widgets::PopupFieldResponse::default() };
            let ff = widgets::popup_value_field(ui, fill_label, &mut f, 0.0..=100.0, "%", LAYER_PCT_W);
            if let Some(tg) = targets {
                for c in &chosen {
                    let mut p = tg.clone();
                    p["blend"] = json!(c.label());
                    actions.push(("layer.setProps".into(), p));
                }
                if fo.changed || so.changed {
                    actions.push(pct_action(tg, "opacity", o, so.drag.or(fo.drag)));
                }
                if ff.changed || sf.changed {
                    actions.push(pct_action(tg, "fill", f, sf.drag.or(ff.drag)));
                }
            }
            hovered.filter(|_| chosen.is_empty())
        })
        .inner
    })
    .inner
}

/// fork: one blend line in the header grid: `row` in the first three columns, then the All
/// Artboards button in the right column (UPSTREAM.md › Artboards panel). Without artboards the
/// column stays empty, so the line keeps the Finder line's edges.
fn hr_grid_row<R>(app: &mut PhotocraftApp, ui: &mut egui::Ui, row: impl FnOnce(&mut egui::Ui, &HrHeaderCols) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let cols = hr_header_cols(ui, ui.available_width());
        let w = cols.lead + 2.0 * LAYER_PCT_W + 2.0 * HR_GRID_GAP + if cols.show_labels { cols.labels.0 + cols.labels.1 } else { 0.0 };
        let h = ui.spacing().interact_size.y.max(HR_GRID_BTN);
        let r = ui.allocate_ui_with_layout(vec2(w, h), egui::Layout::left_to_right(egui::Align::Center), |ui| row(ui, &cols)).inner;
        ui.add_space(HR_GRID_GAP);
        if super::hr_artboards::all_button_width(app) > 0.0 {
            super::hr_artboards::all_button(app, ui, HR_GRID_BTN);
        } else {
            ui.allocate_exact_size(vec2(HR_GRID_BTN, HR_GRID_BTN), Sense::hover());
        }
        r
    })
    .inner
}
