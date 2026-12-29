//! Custom widgets for the PhotoCraft look: cards with pill tabs, thin sliders with round knobs,
//! monospace value fields with dimmed units, toggle switches, primary/secondary buttons.

use egui::{Align2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

use crate::theme::{self, Tokens};

mod angle_dial;
mod color_count;
pub use angle_dial::{angle_dial_line, angle_dial_row};
pub use color_count::color_count_row;
mod type_ahead;
pub use type_ahead::close_list as close_dropdown_list;
pub use type_ahead::list_open as dropdown_list_open;

// fork(toolbar): options bar metrics (UPSTREAM.md › Options bar metrics).
pub mod bar;
mod buttons;
mod color;
mod dropdown;
pub mod field_tab;
pub mod field_wheel;
mod fields;
mod hr_length; // fork(guides-fields-text): a length in the file's px/mm
pub use hr_length::{length_field, length_field_blank, length_field_named, length_text, length_units, set_length_unit};
mod hr_section; // fork: section header with an on/off box
pub mod hr_segmented; // fork(live-effects): segmented buttons for 2–3 choices
pub use hr_segmented::{segmented, segmented_row, segmented_sized};
mod hr_log_row; // fork(pixel-effects): log slider from 0 (UPSTREAM.md › One Blur effect)
pub use hr_log_row::{log_fraction, log_row, log_value};
pub(crate) mod hr_swatch_cell; // fork(colour): one swatch tile (Swatches panel, colour picker)
pub mod hr_toast; // fork(locks, updater): toast card (Updates, locked layers)
pub use hr_section::{section_header, section_open, toggle_section};
mod label_column;
pub(super) mod numeric_expression;
mod panel;
pub mod point_curve;
pub mod press_menu;
mod scrub;
mod slider;
pub mod swap_arrow;
pub(super) mod tab_strip;
pub mod task_bar;
mod text_field;
pub mod text_field_menu;
pub mod tone;
mod units;

pub use buttons::{
    ButtonRole, DialogButton, button_height, button_width, check_box, check_box_fill, checkbox, compact_button, dialog_buttons, primary_button,
    secondary_button, toggle,
};
pub(crate) use color::{color_swatch, paint_well_frame, picker_for, well_radius};
pub use color::{
    checker, checker_at, checker_rounded, color_edit_button_rgb, color_edit_button_srgb, color_edit_button_srgba, color_swatch_button, gradient_rounded,
    hue_color, hue_stops, pick_pos, rgb_histogram,
};
#[cfg(test)]
use color::{checker_tile_id, checker_uv};
// fork: dropdown_grouped (the Swatch Picker's folder list).
pub use dropdown::{
    combo_list, dropdown, dropdown_enabled, dropdown_grouped, dropdown_hovered, dropdown_literal, dropdown_wheel_grouped, dropdown_wheel_grouped_enabled,
    dropdown_wheel_hovered, dropdown_with_tooltips, menu_scroll, swatch_popup,
};
pub(crate) use fields::compact_wrapping_value_field;
#[cfg(test)]
use fields::{FieldOpts, NUMERIC_INPUT_LIMIT, value_field_in};
pub use fields::{
    POPUP_ARROW_W, PopupFieldResponse, VALUE_FIELD_H, compact_value_field, elided_label, elided_label_sensed, popup_value_field, typed_text_parses,
    value_field, value_field_named, value_field_whole, value_field_whole_alerting, value_field_with_trailing,
};
pub use label_column::{LABEL_COLUMN_GAP, column_label, column_label_padded, form_label, label_column_width};
pub(crate) use panel::body_margin;
pub use panel::{
    FOOTER_BAR, chevron_icon, drop_line, footer_height, hairline, panel_footer, panel_menu_button, pill_tab, section_label, style_spectrum_popup_menu, surface,
    vline,
};
pub(crate) use scrub::scrub_label_within;
pub use scrub::{scrub_label, scrub_option_icon, scrub_option_label};
#[cfg(test)]
use slider::DOUBLE_CLICK_S;
pub(crate) use slider::count_notches;
pub use slider::{RowGestures, row_label, second_click, form_slider_line, slider, slider_line, slider_row, slider_row_prec, slider_row_with};
#[cfg(test)]
pub(crate) use slider::{curve_fraction, curve_value};
pub use text_field::{
    INPUT_EVENT_LIMIT, TEXT_FIELD_H, TEXT_FIELD_LIMIT, cap_text_events, focus_first_field, text_field, text_field_ex, text_field_with_trailing,
};
pub use units::{
    FieldUnits, fmt_num, fmt_num_prec, fmt_num2, parse_num, set_field_resolution, unit_decimals, unit_of_key, value_field_extent, value_field_fixed,
    value_field_len, value_field_prec, value_field_prec_blank, value_field_units,
};

pub(crate) use units::parse_num_in; // fork(guides-fields-text)

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "widgets/color_button_tests.rs"]
mod color_button_tests;

#[cfg(test)]
#[path = "widgets/numeric_input_tests.rs"]
mod numeric_input_tests;
