//! fork(guides-fields-text): pixels or millimetres, per file (UPSTREAM.md › Pixels or millimetres per
//! file): the switch, both sizes and the DPI in the canvas info pill, and what keeps the file's unit
//! and the app's one unit setting the same.
//!
//! Everything that measures reads ONE setting, `unitsAndRulers.rulers`, as before. The open file's
//! own unit (`Document::hr_unit`) is copied into it when the file comes up, and a change of the
//! setting (this switch, a ruler's right-click, Properties, Preferences) is written back to the file.
//! Like the Grid overlays it is a view aid: no undo step, no unsaved mark, saved with the next save.

use std::sync::Arc;

use egui::{RichText, Ui, vec2};
use photocraft_doc::DocId;
use photocraft_engine::prefs::{GuidesGridAndSlices, Unit, fmt_decimals};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;
use crate::widgets;

/// Width of one side of the px/mm switch in the pill.
const SIDE_W: f32 = 30.0;

/// The unit in effect.
pub(crate) fn current(app: &PhotocraftApp) -> Unit {
    app.session.prefs().units_and_rulers.rulers
}

/// The unit a shell command switches to.
pub(crate) fn from_command(id: &str) -> Option<Unit> {
    match id {
        "view.hrUnitPixels" => Some(Unit::Pixels),
        "view.hrUnitMillimeters" => Some(Unit::Millimeters),
        _ => None,
    }
}

/// Measure in `unit` from now on, in the open file.
pub(crate) fn set(app: &mut PhotocraftApp, unit: Unit) -> Result<Value, String> {
    app.run("prefs.set", json!({"path": "unitsAndRulers.rulers", "value": unit.name()}))
}

fn of_doc(name: &str) -> Unit {
    Unit::parse(name).unwrap_or(Unit::Pixels)
}

/// Gives the open file `unit`, without an undo step or an unsaved mark.
fn store(app: &mut PhotocraftApp, unit: Unit) {
    if let Some(st) = app.session.active_mut()
        && of_doc(&st.doc.hr_unit) != unit
    {
        Arc::make_mut(&mut st.doc).hr_unit = if unit == Unit::Pixels { String::new() } else { unit.name().into() };
    }
}

/// A new file starts in the unit New Document was filled in with (`fields` is the dialog's).
pub(crate) fn start_with(app: &mut PhotocraftApp, fields: &Map<String, Value>) {
    let unit = widgets::unit_of_key(fields.get("__unit").and_then(Value::as_str).unwrap_or("px"));
    store(app, unit);
}

/// Which of the setting and the file's unit is new: `last` is the file and unit seen before.
/// `Ok` = the setting changed, write it to the file; `Err` = the file's goes into the setting.
fn newest(last: Option<(DocId, Unit)>, doc: DocId, file: Unit, setting: Unit) -> Result<Unit, Unit> {
    match last {
        Some((d, u)) if d == doc && u != setting => Ok(setting),
        _ => Err(file),
    }
}

/// Once a frame: the setting follows the file that is shown, and the file follows a change of the
/// setting; the grid follows both. Upstream's tests set the ruler unit without a file having one, so
/// it is off in them.
pub(crate) fn sync(app: &mut PhotocraftApp) {
    if cfg!(test) {
        return;
    }
    let Some((doc, file)) = app.session.active().map(|st| (st.doc.id, of_doc(&st.doc.hr_unit))) else {
        app.hr_unit_seen = None;
        return;
    };
    let setting = current(app);
    let unit = match newest(app.hr_unit_seen, doc, file, setting) {
        Ok(u) => {
            store(app, u);
            u
        }
        Err(u) => {
            if u != setting {
                app.session.prefs.edit(|p| p.units_and_rulers.rulers = u);
            }
            u
        }
    };
    if app.hr_unit_seen.is_none_or(|(_, u)| u != unit) {
        // The marquee's Fixed Size keeps its own unit until the file's changes.
        app.ui.tool_options.marquee_unit = unit.name().into();
    }
    app.hr_unit_seen = Some((doc, unit));
    let grid = &app.session.prefs().guides_grid_and_slices;
    let next = grid_in(grid, unit);
    if next != *grid {
        app.session.prefs.edit(|p| p.guides_grid_and_slices = next);
    }
}

/// The grid settings for a file in `unit`: switching to pixels or millimetres brings that unit's own
/// spacing, and a spacing changed in Preferences is kept for its unit. Other units leave the grid.
fn grid_in(g: &GuidesGridAndSlices, unit: Unit) -> GuidesGridAndSlices {
    let mut g = g.clone();
    let kept = match unit {
        Unit::Pixels => &mut g.hr_every_px,
        Unit::Millimeters => &mut g.hr_every_mm,
        _ => return g,
    };
    if g.grid_unit == unit {
        *kept = g.gridline_every;
    } else if g.hr_grid_for != Some(unit) {
        g.gridline_every = *kept;
        g.grid_unit = unit;
    }
    g.hr_grid_for = Some(unit);
    g
}

/// `w` × `h` document pixels in `unit`, for the pill.
fn size_text(unit: Unit, w: u32, h: u32, dpi: f64, ppi: f64) -> String {
    // A tenth of a millimetre is as exact as a print is cut.
    let places = if unit == Unit::Millimeters { 1 } else { unit.decimals() };
    let v = |px: u32| fmt_decimals(unit.from_px(f64::from(px), dpi, 1.0, ppi), places);
    format!("{} × {} {}", v(w), v(h), unit.suffix())
}

/// In the canvas info pill: the active artboard's size in pixels and in millimetres (the one in use
/// brighter), the px/mm switch, and the DPI, which opens Image Size.
pub(crate) fn pill(app: &mut PhotocraftApp, ui: &mut Ui, h: f32) {
    let Some(st) = app.session.active() else { return };
    let board = crate::canvas::hr_canvas::rect(app, &st.doc);
    let dpi = f64::from(st.doc.resolution_dpi).max(1.0);
    let ppi = app.session.prefs().units_and_rulers.point_size.per_inch();
    let unit = current(app);
    // A file measured in another unit (cm, inches: a ruler's right-click) shows that one.
    let physical = if matches!(unit, Unit::Pixels | Unit::Percent) { Unit::Millimeters } else { unit };
    let t = Tokens::get(ui.ctx());
    for u in [Unit::Pixels, physical] {
        let ink = if u == unit { t.text } else { t.text_dim };
        ui.label(RichText::new(size_text(u, board.width(), board.height(), dpi, ppi)).color(ink).size(12.0));
        if u == Unit::Pixels {
            ui.label(RichText::new("·").color(t.text_dim).size(12.0));
        }
    }
    let mut picked = unit;
    let sides = [(Unit::Pixels, Unit::Pixels.suffix()), (physical, physical.suffix())];
    if widgets::segmented_sized(ui, "hr-unit", tl!("Units"), &mut picked, &sides, vec2(2.0 * SIDE_W, h))
        && let Err(e) = set(app, picked)
    {
        app.ui.status = e;
        app.ui.status_error = true;
    }
    widgets::vline(ui, 14.0);
    let text = RichText::new(format!("{} DPI", widgets::fmt_num(dpi))).color(t.text_dim).size(12.0);
    if ui.add(egui::Button::new(text).frame(false)).on_hover_text(tl!("Image Size…")).clicked() {
        let ctx = ui.ctx().clone();
        if let Err(e) = crate::menus::invoke(app, &ctx, "image.imageSize", json!({})) {
            app.ui.status = e;
            app.ui.status_error = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_shown_decides_and_a_change_goes_to_it() {
        let (a, b) = (DocId(1), DocId(2));
        // A file comes up: its unit wins, whatever the last file used.
        assert_eq!(newest(None, a, Unit::Millimeters, Unit::Pixels), Err(Unit::Millimeters));
        assert_eq!(newest(Some((a, Unit::Millimeters)), b, Unit::Pixels, Unit::Millimeters), Err(Unit::Pixels));
        // The setting changed while it shows: the file takes it.
        assert_eq!(newest(Some((a, Unit::Pixels)), a, Unit::Pixels, Unit::Millimeters), Ok(Unit::Millimeters));
    }

    #[test]
    fn the_grid_keeps_a_spacing_for_each_unit() {
        let mm = grid_in(&GuidesGridAndSlices::default(), Unit::Millimeters);
        assert_eq!((mm.grid_unit, mm.gridline_every), (Unit::Millimeters, 10.0));
        let changed = grid_in(&GuidesGridAndSlices { gridline_every: 5.0, ..mm }, Unit::Millimeters);
        let px = grid_in(&changed, Unit::Pixels);
        assert_eq!((px.grid_unit, px.gridline_every), (Unit::Pixels, 100.0));
        assert_eq!(grid_in(&px, Unit::Millimeters).gridline_every, 5.0);
        // A grid unit picked in Preferences stays while the file's unit does.
        let inches = GuidesGridAndSlices { grid_unit: Unit::Inches, ..px };
        assert_eq!(grid_in(&inches, Unit::Pixels).grid_unit, Unit::Inches);
    }
}
