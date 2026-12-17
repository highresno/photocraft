//! fork(colour): the Color Picker's face outside its dialog, applied live (UPSTREAM.md › One
//! colour picker everywhere). Magnus 2026-12-17: every colour picker in the app must be his
//! compact Color Picker, always, everywhere. So the Color panel, the side box of the brush picker
//! and a shape's Fill/Stroke box draw the very same face ([`super::hr_popover::face`]): the same
//! tabs, field, tracks, value field and swatch row, from the same code. What differs is only that
//! a change applies at once instead of on OK, and there is no image eyedropper (only a dialog can
//! sample the image).
//!
//! The picker state (`color` and the kept HSB/Lab/CMYK values) lives in egui memory per place,
//! and is set again from the colour shown whenever that changes elsewhere (a swatch, an undo).

use serde_json::{Map, Value, json};

use super::hr_popover::{Face, RowEvent, add_swatch, chip_pair, editing_label, face, swap_default};
use super::{Keep, hex, initial_fields, parse_hex, set_rgb};
use crate::PhotocraftApp;
use crate::theme::Tokens;

/// What a live face did this frame.
pub(crate) struct Live {
    /// The new colour, while it changes.
    pub color: Option<[f32; 3]>,
    /// Alt/Ctrl-click on a swatch: that colour for the colour not being edited.
    pub other: Option<[f32; 3]>,
    /// + on the swatch row: add the colour to this folder.
    pub add: Option<String>,
}

/// The face on `rgb`, its state kept under `id`. `cfg` as for the dialog, without its pipette.
pub(crate) fn live(ui: &mut egui::Ui, id: egui::Id, rgb: [f32; 3], cfg: &Face) -> Live {
    let mut f: Map<String, Value> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let shown = hex(rgb);
    if f.get("color").and_then(Value::as_str) != Some(shown.as_str()) {
        // Changed elsewhere: start from it, keeping the chosen tab component, Only Web Colors and
        // the folder picked in the row. Not snapped here: showing a colour never changes it.
        let mut fresh = initial_fields("live", "", rgb);
        for key in ["__mode", "__webOnly", "__hrFolder"] {
            if let Some(v) = f.get(key) {
                fresh.insert(key.into(), v.clone());
            }
        }
        // The values tab must never grab the keyboard focus.
        fresh.insert("__focused".into(), json!(true));
        f = fresh;
    }
    let mut out = Live { color: None, other: None, add: None };
    match face(ui, &mut f, cfg) {
        Some(RowEvent::Take(c, true)) => out.other = Some(c),
        Some(RowEvent::Take(c, false)) => set_rgb(&mut f, c, Keep::Nothing),
        Some(RowEvent::Add(folder)) => out.add = Some(folder),
        None => {}
    }
    let now = f.get("color").and_then(Value::as_str).unwrap_or_default().to_string();
    if now != shown {
        out.color = parse_hex(&now);
    }
    if out.add.is_some() {
        // The + adds what the face shows, with its inks when it was picked as CMYK.
        ui.data_mut(|d| d.insert_temp(id.with("add"), f.clone()));
    }
    ui.data_mut(|d| d.insert_temp(id, f));
    out
}

/// Set a tool colour from a live picker: `tools.setColors`, coalesced per gesture so a drag is
/// one History step, then the recolouring every colour change does (type, selected shapes).
pub(crate) fn set_tool_colour(app: &mut PhotocraftApp, ctx: &egui::Context, background: bool, rgb: [f32; 3]) {
    let gesture = crate::apply_color::gesture(ctx);
    let key = if background { "background" } else { "foreground" };
    let mut p = json!({ key: hex(rgb) });
    if let Some(g) = &gesture {
        p["coalesce"] = json!(format!("hr-colour:{g}"));
    }
    match app.run("tools.setColors", p) {
        Ok(_) if background => crate::apply_color::background_changed(app, gesture),
        Ok(_) => crate::apply_color::foreground_changed(app, gesture),
        Err(e) => {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

/// The tool colours in the picker's face, applied live: the foreground/background chips (a click
/// picks which one is edited, shared with the toolbar's Color panel choice), the editing label,
/// swap and default, then the face. The Color panel and the brush picker's side box.
pub(crate) fn tool_colours(app: &mut PhotocraftApp, ui: &mut egui::Ui, id: egui::Id, width: f32) {
    let t = Tokens::get(ui.ctx());
    let ctx = ui.ctx().clone();
    let rgb = |c: [f32; 4]| [c[0], c[1], c[2]].map(|v| v.clamp(0.0, 1.0));
    let (fg, bg) = (rgb(app.session.tools.foreground), rgb(app.session.tools.background));
    let editing_bg = app.ui.color_panel.background;
    let mut action = None;
    ui.allocate_ui_with_layout(egui::vec2(width, 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if let Some(which) = chip_pair(ui, &t, fg, bg, editing_bg) {
            app.ui.color_panel.background = which == "background";
        }
        editing_label(ui, &t, app.ui.color_panel.background, if app.ui.color_panel.background { bg } else { fg });
        let (swap, default) = swap_default(ui, &t);
        action = if swap {
            Some(crate::hr_brush_popup::ColorPick::Swap)
        } else if default {
            Some(crate::hr_brush_popup::ColorPick::Defaults)
        } else {
            None
        };
    });
    if let Some(a) = action {
        crate::hr_brush_popup::apply(app, a);
        return;
    }
    let editing_bg = app.ui.color_panel.background;
    let lib = crate::paint_picker::library(&app.session, &ctx);
    let open = app.ui.presets_ui.hr_swatch_open.clone();
    remember_folder(&ctx, &open);
    let cfg = Face { lib: &lib, open: &open, width, pipette: false, can_add: true };
    let out = live(ui, id, if editing_bg { bg } else { fg }, &cfg);
    if let Some(c) = out.color {
        set_tool_colour(app, &ctx, editing_bg, c);
    }
    if let Some(c) = out.other {
        set_tool_colour(app, &ctx, !editing_bg, c);
    }
    if let Some(folder) = out.add
        && let Some(f) = ctx.data(|d| d.get_temp::<Map<String, Value>>(id.with("add")))
    {
        add_swatch(app, &f, &folder);
    }
}

/// The Color panel: [`tool_colours`] as wide as the dock, with the dock's focus tracking for
/// typed values.
pub(crate) fn color_panel(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let width = ui.available_width().max(160.0);
    ui.spacing_mut().item_spacing = egui::vec2(6.0, 10.0);
    tool_colours(app, ui, egui::Id::unique("hr-color-panel"), width);
    crate::apply_color::track_focus(ui.ctx());
}

fn folder_id() -> egui::Id {
    egui::Id::unique("hr-colour-shown-folder")
}

/// Note the Swatches panel's open folder for faces drawn where the app is out of reach (a
/// shape's Fill/Stroke box): the picker dialog, the Color panel and the Swatches panel call it.
pub(crate) fn remember_folder(ctx: &egui::Context, open: &str) {
    if ctx.data(|d| d.get_temp::<String>(folder_id())).as_deref() != Some(open) {
        ctx.data_mut(|d| d.insert_temp(folder_id(), open.to_string()));
    }
}

/// The Swatches panel's open folder as last noted by [`remember_folder`].
pub(crate) fn shown_folder(ctx: &egui::Context) -> String {
    ctx.data(|d| d.get_temp::<String>(folder_id())).unwrap_or_default()
}
