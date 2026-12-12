//! fork(toolbar): one set of metrics for the tool options bar under the menu (UPSTREAM.md › Options bar
//! metrics). Every tool's options use the shared widgets (value fields, dropdowns, buttons, icon
//! buttons, separators, labels); while the bar draws, those widgets read their size from here, so
//! every control in the bar has the same height, radius and spacing whatever the tool asked for.

use egui::{Context, Id, LayerId, Ui};

/// Height of every control in the bar: number fields, dropdowns, buttons and icon buttons.
pub const CONTROL_H: f32 = 26.0;
/// Glyph size inside an icon button.
pub const ICON_GLYPH: f32 = 16.0;
/// Number field widths: a short value (a percent, a tolerance, a few pixels) and a long one.
pub const FIELD_S: f32 = 60.0;
pub const FIELD_L: f32 = 80.0;
/// Gap between two controls, and between a label and the field it names.
pub const ITEM_GAP: f32 = 8.0;
pub const LABEL_GAP: f32 = 5.0;
/// Gap inside a group of icon buttons that work as one segmented control (selection modes).
pub const SEGMENT_GAP: f32 = 2.0;
/// Height of the hairline between two groups.
pub const SEPARATOR_H: f32 = 18.0;

fn key() -> Id {
    Id::NULL.with("hr-options-bar-layer")
}

/// The bar starts drawing in `ui`: its widgets take the standard metrics until [`end`].
pub fn begin(ui: &mut Ui) {
    let layer = ui.layer_id();
    ui.ctx().data_mut(|d| d.insert_temp(key(), Some(layer)));
    let s = ui.spacing_mut();
    s.interact_size.y = CONTROL_H;
    s.item_spacing.x = ITEM_GAP;
}

/// The bar has finished drawing.
pub fn end(ctx: &Context) {
    ctx.data_mut(|d| d.insert_temp::<Option<LayerId>>(key(), None));
}

/// Whether `ui` is the options bar itself (a popup opened from it is another layer and keeps its
/// own sizes).
pub fn active(ui: &Ui) -> bool {
    ui.ctx().data(|d| d.get_temp::<Option<LayerId>>(key())).flatten() == Some(ui.layer_id())
}

/// The standard width for a number field a tool asked to be `width` wide: short fields share one
/// width and long ones another; an unusually wide one keeps its width.
pub fn field_width(width: f32) -> f32 {
    if width <= 66.0 {
        FIELD_S
    } else if width <= 100.0 {
        FIELD_L
    } else {
        width
    }
}

/// The standard size for an icon button a tool asked to be `size` wide, and its glyph. Only the
/// usual toolbar sizes are snapped; a deliberately small or large one keeps its own.
pub fn icon_button(size: f32, glyph: f32) -> (f32, f32) {
    if (20.0..=30.0).contains(&size) { (CONTROL_H, ICON_GLYPH) } else { (size, glyph) }
}
