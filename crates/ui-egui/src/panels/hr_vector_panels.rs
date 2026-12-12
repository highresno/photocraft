//! fork(vector-panels): the Align and Pathfinder panels, laid out and behaving like Vector's (UPSTREAM.md › Merge
//! Shapes panel, › Align panel like Vector's). Ordinary dockable panels (Window › Align, Window ›
//! Pathfinder), in Pixel and Vector mode alike.
//!
//! - Align: Align Objects, Distribute Objects, Distribute Spacing with its value and Align To
//!   (Selection, Key Object, Artboard), through `align.objects` / `align.distribute` /
//!   `align.distributeSpacing`. The key object is the active layer (the last one clicked).
//! - Pathfinder: Shape Modes (Alt-click makes a compound shape: one shape layer whose parts keep
//!   the mode, Photo's live combine) with Expand, Pathfinders, and a panel menu with Repeat,
//!   Pathfinder Options, Make and Expand Compound Shape. Runs `vector.pathfinder` on the selected
//!   vector shapes or Vector layer.

use photocraft_doc::{LayerContent, LayerId};
use serde_json::{Value, json};

use crate::theme::Tokens;
use crate::{PhotocraftApp, icons, widgets};

// ---------- shared ----------

fn run(app: &mut PhotocraftApp, id: &str, params: Value) {
    if let Err(e) = app.run(id, params) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

fn get<T: Clone + Send + Sync + serde::Serialize + for<'de> serde::Deserialize<'de> + 'static>(ui: &egui::Ui, key: &str, default: T) -> T {
    ui.ctx().data_mut(|d| d.get_persisted::<T>(egui::Id::unique(("hr-vector-panels", key))).unwrap_or(default))
}

fn put<T: Clone + Send + Sync + serde::Serialize + for<'de> serde::Deserialize<'de> + 'static>(ui: &egui::Ui, key: &str, value: T) {
    ui.ctx().data_mut(|d| d.insert_persisted(egui::Id::unique(("hr-vector-panels", key)), value));
}

/// The icon button of the fork's vector panels (Stroke, Align, Merge Shapes): one size for all.
pub(crate) fn icon_button(ui: &mut egui::Ui, icon: &str, tip: &str, selected: bool, enabled: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| icons::button_with_icon_size(ui, icon, 28.0, 18.0, selected, tip)).inner
}

/// Buttons in groups on one line, a wider gap between groups (Vector's layout).
fn groups(ui: &mut egui::Ui, groups: &[&[usize]], mut each: impl FnMut(&mut egui::Ui, usize)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(1.0, 2.0);
        for (i, g) in groups.iter().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
            }
            for k in *g {
                each(ui, *k);
            }
        }
    });
}

/// A small dim line of text in those panels (hints and field labels).
pub(crate) fn hint(ui: &mut egui::Ui, text: &str) {
    let t = Tokens::get(ui.ctx());
    ui.label(egui::RichText::new(text).size(11.5).color(t.text_dim));
}

// ---------- Pathfinder ----------

/// (op, icon, label, compound-shape command for Alt-click).
const SHAPE_MODES: [(&str, &str, &str, &str); 4] = [
    ("unite", "path-op-combine", "Unite", "layer.combineShapes.unite"),
    ("minusFront", "path-op-subtract", "Minus Front", "layer.combineShapes.subtractFrontShape"),
    ("intersect", "path-op-intersect", "Intersect", "layer.combineShapes.intersectShapeAreas"),
    ("exclude", "path-op-exclude", "Exclude", "layer.combineShapes.excludeOverlappingShapes"),
];

/// (op, icon, label) of the Pathfinders row.
const PATHFINDERS: [(&str, &str, &str); 6] = [
    ("divide", "path-op-divide", "Divide"),
    ("trim", "path-op-trim", "Trim"),
    ("merge", "path-op-merge", "Merge"),
    ("crop", "path-op-crop", "Crop"),
    ("outline", "path-op-outline", "Outline"),
    ("minusBack", "path-op-minus-back", "Minus Back"),
];

const EXPAND: &str = "layer.combineShapes.mergeShapeComponents";

/// Pathfinder Options (Vector's panel menu), kept between sessions.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct PfOptions {
    precision: f64,
    remove_redundant: bool,
    remove_unpainted: bool,
}

impl Default for PfOptions {
    fn default() -> Self {
        PfOptions { precision: 0.01, remove_redundant: false, remove_unpainted: false }
    }
}

/// How many vector shapes Pathfinder would take: the selected ones, and those inside a selected
/// Vector layer.
fn shape_count(app: &PhotocraftApp) -> usize {
    let Some(d) = app.session.active() else { return 0 };
    let sel = d.selected_layers();
    d.doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| matches!(l.content, LayerContent::Shape(_)) && !photocraft_engine::cmd::hr_vector_fx::is_generated(l))
        .filter(|(_, _, l)| sel.contains(&l.id) || photocraft_engine::hr_vector_layer::owner(&d.doc, l.id).is_some_and(|v| sel.contains(&v)))
        .count()
}

fn label_of(op: &str) -> &'static str {
    SHAPE_MODES.iter().map(|m| (m.0, m.2)).chain(PATHFINDERS.iter().map(|m| (m.0, m.2))).find(|(o, _)| *o == op).map_or("Pathfinder", |m| m.1)
}

fn run_op(app: &mut PhotocraftApp, ui: &egui::Ui, op: &str) {
    let o: PfOptions = get(ui, "pf-options", PfOptions::default());
    let p = json!({"op": op, "precision": o.precision, "removeRedundantPoints": o.remove_redundant, "removeUnpainted": o.remove_unpainted});
    match app.run("vector.pathfinder", p) {
        Ok(_) => put(ui, "pf-last", op.to_string()),
        Err(e) => {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

/// Window › Pathfinder.
pub(crate) fn merge_shapes_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let n = shape_count(app);
    let alt = ui.input(|i| i.modifiers.alt);
    let expand_on = app.session.is_enabled(EXPAND) && n == 1;
    ui.horizontal(|ui| {
        widgets::section_label(ui, tl!("Shape Modes:"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| pf_menu(app, ui, n));
    });
    groups(ui, &[&[0, 1, 2, 3]], |ui, k| {
        let (op, icon, label, compound) = SHAPE_MODES[k];
        let tip = format!("{}\n{}", tl!(label), tl!("Alt-click: make a compound shape"));
        if icon_button(ui, icon, &tip, false, n >= 2).clicked() {
            if alt {
                run(app, compound, json!({}));
            } else {
                run_op(app, ui, op);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(2.0);
        if ui.add_enabled(expand_on, egui::Button::new(tl!("Expand"))).on_hover_text(tl!("Expand Compound Shape")).clicked() {
            run(app, EXPAND, json!({}));
        }
    });
    ui.add_space(4.0);
    widgets::section_label(ui, tl!("Pathfinders:"));
    groups(ui, &[&[0, 1, 2, 3, 4, 5]], |ui, k| {
        let (op, icon, label) = PATHFINDERS[k];
        let need = photocraft_engine::cmd::hr_pathfinder_cmds::minimum_operands(op);
        if icon_button(ui, icon, tl!(label), false, n >= need).clicked() {
            run_op(app, ui, op);
        }
    });
    if n < 2 {
        ui.add_space(4.0);
        // One shape: Divide and Outline already work on it (minimum_operands), so say so.
        hint(
            ui,
            if n == 1 {
                tl!("One shape: Divide and Outline. Select two or more for the rest.")
            } else {
                tl!("Select two or more vector shapes, or a Vector layer.")
            },
        );
    }
}

/// The panel menu: Repeat, Pathfinder Options, Make and Expand Compound Shape.
fn pf_menu(app: &mut PhotocraftApp, ui: &mut egui::Ui, n: usize) {
    let btn = widgets::panel_menu_button(ui);
    let last: String = get(ui, "pf-last", String::new());
    egui::Popup::menu(&btn).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        widgets::style_spectrum_popup_menu(ui);
        ui.set_min_width(220.0);
        let repeat = if last.is_empty() { tl!("Repeat Pathfinder").to_string() } else { format!("{} {}", tl!("Repeat"), tl!(label_of(&last))) };
        let need = if last.is_empty() { usize::MAX } else { photocraft_engine::cmd::hr_pathfinder_cmds::minimum_operands(&last) };
        if ui.add_enabled(n >= need, egui::Button::new(repeat)).clicked() {
            run_op(app, ui, &last);
            ui.close();
        }
        ui.separator();
        ui.label(egui::RichText::new(tl!("Pathfinder Options")).strong());
        let mut o: PfOptions = get(ui, "pf-options", PfOptions::default());
        let before = (o.precision, o.remove_redundant, o.remove_unpainted);
        ui.horizontal(|ui| {
            ui.label(tl!("Precision:"));
            ui.add(
                egui::DragValue::new(&mut o.precision).range(0.001..=100.0).speed(0.01).max_decimals(3).suffix(" px").custom_parser(crate::widgets::parse_num),
            );
        });
        ui.checkbox(&mut o.remove_redundant, tl!("Remove Redundant Points"));
        ui.checkbox(&mut o.remove_unpainted, tl!("Divide and Outline Will Remove Unpainted Artwork"));
        if before != (o.precision, o.remove_redundant, o.remove_unpainted) {
            put(ui, "pf-options", o);
        }
        ui.separator();
        if ui.add_enabled(n >= 2, egui::Button::new(tl!("Make Compound Shape"))).clicked() {
            run(app, "layer.combineShapes.unite", json!({}));
            ui.close();
        }
        if ui.add_enabled(app.session.is_enabled(EXPAND) && n == 1, egui::Button::new(tl!("Expand Compound Shape"))).clicked() {
            run(app, EXPAND, json!({}));
            ui.close();
        }
    });
}

// ---------- Align ----------

/// Align To: Selection, Key Object or Artboard.
const ALIGN_TO: [(&str, &str, &str); 3] = [
    ("selection", "dc-alignto-selection", "Align to Selection"),
    ("key", "dc-alignto-key", "Align to Key Object"),
    ("artboard", "dc-alignto-artboard", "Align to Artboard"),
];

/// Align Objects buttons in Vector's order: (icon, tooltip, params).
fn align_buttons() -> [(&'static str, &'static str, Value); 7] {
    [
        ("align-edge-left", "Horizontal Align Left", json!({"horizontal": "left"})),
        ("align-edge-hcenter", "Horizontal Align Center", json!({"horizontal": "center"})),
        ("align-edge-right", "Horizontal Align Right", json!({"horizontal": "right"})),
        ("dc-al-center", "Horizontal & Vertical Align Center", json!({"horizontal": "center", "vertical": "center"})),
        ("align-edge-top", "Vertical Align Top", json!({"vertical": "top"})),
        ("align-edge-vcenter", "Vertical Align Center", json!({"vertical": "center"})),
        ("align-edge-bottom", "Vertical Align Bottom", json!({"vertical": "bottom"})),
    ]
}

/// Distribute Objects buttons in Vector's order.
fn distribute_buttons() -> [(&'static str, &'static str, Value); 6] {
    [
        ("distribute-top", "Vertical Distribute Top", json!({"vertical": "top"})),
        ("distribute-vcenter", "Vertical Distribute Center", json!({"vertical": "center"})),
        ("distribute-bottom", "Vertical Distribute Bottom", json!({"vertical": "bottom"})),
        ("distribute-left", "Horizontal Distribute Left", json!({"horizontal": "left"})),
        ("distribute-hcenter", "Horizontal Distribute Center", json!({"horizontal": "center"})),
        ("distribute-right", "Horizontal Distribute Right", json!({"horizontal": "right"})),
    ]
}

/// The key object while Align to Key Object is on: the active layer, else the topmost selected.
fn key_layer(app: &PhotocraftApp) -> Option<(LayerId, String)> {
    let d = app.session.active()?;
    let sel = d.selected_layers();
    let id = d.active_layer.filter(|a| sel.contains(a)).or_else(|| sel.last().copied())?;
    Some((id, d.doc.layer(id).map(|l| l.name.clone()).unwrap_or_default()))
}

/// `to` (and `key`) params for the current Align To choice.
fn to_params(app: &PhotocraftApp, to: &str, mut p: Value) -> Value {
    p["to"] = json!(to);
    if to == "key"
        && let Some((id, _)) = key_layer(app)
    {
        p["key"] = json!(id.0);
    }
    p
}

/// Window › Align.
pub(crate) fn align_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let n = app.session.active().map_or(0, |d| d.selected_layers().len());
    let mut to: String = get(ui, "align-to", "selection".to_string());
    // Key Object needs two or more layers; one layer aligns to its artboard (Vector).
    if to == "key" && n < 2 {
        to = "selection".into();
    }
    let shown_to = if n == 1 { "artboard" } else { to.as_str() }.to_string();

    widgets::section_label(ui, tl!("Align Objects:"));
    let align = align_buttons();
    groups(ui, &[&[0, 1, 2], &[3], &[4, 5, 6]], |ui, k| {
        let (icon, tip, p) = &align[k];
        if icon_button(ui, icon, tl!(tip), false, n >= 1).clicked() {
            let p = to_params(app, &to, p.clone());
            run(app, "align.objects", p);
        }
    });
    ui.add_space(2.0);
    widgets::hairline(ui);
    widgets::section_label(ui, tl!("Distribute Objects:"));
    let spacing: f64 = get(ui, "align-spacing", 0.0);
    let keyed = to == "key";
    let dist = distribute_buttons();
    groups(ui, &[&[0, 1, 2], &[3, 4, 5]], |ui, k| {
        let (icon, tip, p) = &dist[k];
        let on = n >= 3 || (n >= 2 && (keyed || to == "artboard"));
        if icon_button(ui, icon, tl!(tip), false, on).clicked() {
            let mut p = to_params(app, &to, p.clone());
            if keyed {
                p["spacing"] = json!(spacing);
            }
            run(app, "align.distribute", p);
        }
    });
    ui.add_space(2.0);
    widgets::hairline(ui);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            widgets::section_label(ui, tl!("Distribute Spacing:"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                for (axis, icon, tip) in
                    [("vertical", "dc-dist-vspace", "Vertical Distribute Space"), ("horizontal", "dc-dist-hspace", "Horizontal Distribute Space")]
                {
                    let on = n >= 3 || (n >= 2 && (keyed || to == "artboard"));
                    if icon_button(ui, icon, tl!(tip), false, on).clicked() {
                        let mut p = to_params(app, &to, json!({"axis": axis}));
                        if keyed {
                            p["spacing"] = json!(spacing);
                        }
                        run(app, "align.distributeSpacing", p);
                    }
                }
                ui.add_space(4.0);
                let mut v = spacing;
                let r = ui
                    .add_enabled(
                        keyed,
                        egui::DragValue::new(&mut v).range(0.0..=100_000.0).speed(0.5).max_decimals(2).suffix(" px").custom_parser(crate::widgets::parse_num),
                    )
                    .on_hover_text(tl!("Spacing from the key object"));
                if r.changed() {
                    put(ui, "align-spacing", v);
                }
            });
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            widgets::section_label(ui, tl!("Align To:"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                for (value, icon, tip) in ALIGN_TO {
                    let on = value != "key" || n >= 2;
                    if icon_button(ui, icon, tl!(tip), shown_to == value, on).clicked() {
                        put(ui, "align-to", value.to_string());
                    }
                }
            });
        });
    });
    if keyed && let Some((_, name)) = key_layer(app) {
        ui.add_space(2.0);
        hint(ui, &format!("{} {name}", tl!("Key object:")));
    }
    if n == 0 {
        ui.add_space(4.0);
        hint(ui, tl!("Select one or more layers or vector shapes."));
    }
}
