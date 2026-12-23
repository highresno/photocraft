pub(crate) mod align_bar; // fork(vector-panels): crate-wide for the Align panel
pub mod analysis_ui;
pub mod anchor_tools;
pub mod artboard_tool;
pub mod bg_eraser_popup;
pub(crate) mod brush_cursor;
pub mod brush_picker;
pub mod brush_refusal;
pub mod brush_resize;
pub(super) mod cam_transform;
pub mod cas_transform;
pub mod corner_radius;
pub mod crop_mode;
pub mod crop_overlay;
pub mod crop_presets;
pub mod crop_shield;
pub mod crop_size;
pub mod crop_straighten;
pub mod crop_task_bar;
pub mod crop_ui;
pub mod direct_select;
pub mod eraser_ui;
pub mod eyedropper_ui;
pub mod frame_tool;
pub mod gradient_ui;
pub(crate) mod hr_anchor_edit; // fork(vector-tools): UPSTREAM.md › Vector-style path tools
pub mod hr_brush_popup; // fork(brushes): UPSTREAM.md › Brush shortcuts and popup
pub mod hr_brush_wheel; // fork(colour): UPSTREAM.md › Compact color picker
pub(crate) mod hr_shared_eraser_brush; // fork(brushes): UPSTREAM.md › Eraser shares the Brush's brush
pub(crate) mod hr_color_sides; // fork(colour): UPSTREAM.md › Pixel and Vector colours
pub mod hr_context_bar; // fork(menus-prompts): UPSTREAM.md › Contextual task bar
pub(crate) mod hr_edit_artboards; // fork(artboards): UPSTREAM.md › Edit Artboards toggle
pub(crate) mod hr_live_corners; // fork(vector-tools): UPSTREAM.md › Live corners on paths
pub(crate) mod hr_live_shape; // fork(vector-tools): UPSTREAM.md › Shapes follow point edits live
pub(crate) mod hr_move_select; // fork(transform): UPSTREAM.md › Move tool transform box
pub(crate) mod hr_path_guides; // fork(vector-tools): UPSTREAM.md › Vector-style path tools
pub(crate) mod hr_path_transform; // fork(vector-tools): UPSTREAM.md › Free Transform Path box on selected anchors
pub(crate) mod hr_scissors; // fork(vector-tools): UPSTREAM.md › Scissors tool
pub(crate) mod hr_width_tool; // fork(vector-tools): UPSTREAM.md › Width tool
pub(crate) mod hr_shape_builder; // fork(vector-tools): UPSTREAM.md › Shape Builder tool
pub(crate) mod hr_shape_paint; // fork(vector-panels): UPSTREAM.md › Vector-style path tools
pub(crate) mod hr_style_picker; // fork(colour): UPSTREAM.md › Style Picker tool
pub(crate) mod hr_tool_list; // fork(toolbar): UPSTREAM.md › Tool list
pub(crate) mod hr_vector_mask_view; // fork(masks): UPSTREAM.md › Vector-style path tools
pub(crate) mod hr_vector_paint; // fork(vector-panels): UPSTREAM.md › Pixel tools on vectors
pub(crate) mod hr_vector_tools; // fork(vector-tools): UPSTREAM.md › Illustrator-style vector tools
pub mod lasso_ui;
pub mod magnetic_lasso_ui;
pub mod move_box;
pub mod move_distance;
pub mod move_hover;
pub mod move_lock;
pub mod move_mods;
pub mod object_finder;
pub(super) mod paint_picker;
pub mod path_components;
pub mod perspective_crop_ui;
pub mod perspective_ui;
pub mod puppet_ui;
pub mod retouch_ui;
pub mod shape_bounds_box;
pub(super) mod shape_gradient_ui;
pub(super) mod shape_options;
pub(super) mod shape_paint_ui;
pub mod shape_stroke_ui;
pub mod slice_ui;
pub mod stroke_constraint;
pub mod stroke_trace;
pub mod stroke_trail;
pub mod symmetry_ui;
pub(super) mod tool_reset;
pub mod transform_fx;
pub mod transform_tex;
pub mod transform_tool;
pub(super) mod type_box_preview;
pub(super) mod type_font_preview;
pub mod type_path_placement;
pub mod type_tool;
pub(super) mod type_transform;
pub mod vector_ui;
pub mod warp_preview;
pub mod zoom_tool;

#[cfg(test)]
mod gradient_mode_greyed_tests;

#[cfg(test)]
mod count_show_extras_tests;
#[cfg(test)]
mod crop_options_labels_tests;
#[cfg(test)]
mod gradient_options_bar_mode_tests;
#[cfg(test)]
mod gradient_refusal_messages_tests;
#[cfg(test)]
mod line_tool_defaults_tests;

#[cfg(test)]
mod remove_default_size_tests;
