//! fork(search-names): every engine command this fork adds, registered from ONE list (UPSTREAM.md › Every
//! feature in Search).
//!
//! A new fork command module goes in [`specs`]. The command search (Ctrl+Space,
//! `ui-egui/src/hr_search.rs`) lists every id in [`ids`] automatically, unless it is already in a
//! menu or is named there as internal (a step a tool, panel or drag runs with its own params).

use super::CommandSpec;

/// The fork's command modules, in registration order.
pub(crate) fn specs() -> Vec<CommandSpec> {
    let mut v = Vec::new();
    v.extend(crate::path_edit_cmds::hr_round_corners_specs()); // live corners
    v.extend(crate::path_edit_cmds::hr_cut_specs()); // Scissors
    v.extend(crate::path_edit_cmds::hr_join_specs()); // Join, Cut at Selected Anchor Points
    v.extend(super::hr_shy_cmds::specs()); // shy layers
    v.extend(super::hr_lock_cmds::specs()); // Unlock All Layers, Lock Others
    v.extend(crate::fx_layer_cmds::specs()); // effect layers
    v.extend(super::hr_pathfinder_cmds::specs()); // Pathfinder
    v.extend(super::hr_mask_transfer::specs()); // one mask behaviour everywhere
    v.extend(super::hr_anim_cmds::specs()); // Animation mode
    v.extend(super::hr_frames_cmds::specs()); // Animation mode › Frame layers
    v.extend(super::hr_mask_frames_cmds::specs()); // Animation mode › Mask per Frame
    v.extend(super::hr_export_cmds::specs()); // Animation mode › video export
    v.extend(super::hr_vector_tools_cmds::specs()); // Illustrator-style vector tools
    v.extend(super::hr_width_cmds::specs()); // Width tool
    v.extend(super::hr_vector_fx::specs()); // live vector effects
    v.extend(super::hr_apply_effects::specs()); // Apply All Effects
    v.extend(super::layer_multi_cmds::hr_align::specs()); // Align panel like Vector's
    v.extend(super::hr_shape_builder_cmds::specs()); // Shape Builder
    v.extend(super::hr_trace_cmds::specs()); // fork(image-trace): Image Trace, Simplify, Smooth
    v.extend(super::hr_genfill_cmds::specs()); // Generative Fill
    v.extend(super::hr_vector_paint_cmds::specs()); // Pixel tools on vectors
    v.extend(super::hr_style_picker_cmds::specs()); // Style Picker tool
    v.extend(super::hr_orient_cmds::specs()); // Reset Transform and turned box
    v.extend(super::hr_placement::specs()); // Transform panel
    v.extend(super::hr_linked::specs()); // Linked Duplicate
    v.extend(super::edit_cmds::hr_path_copy_specs()); // Copy paths as vector shapes
    v.extend(super::hr_blur::specs()); // one Blur effect
    v.extend(super::hr_warp_fx::specs()); // Puppet and Perspective Warp effects
    v.extend(crate::fx_layer_cmds::hr_look_group::specs()); // Looks
    v.extend(super::smart_cmds::hr_fx_lock::specs()); // Effect locks
    v.extend(super::hr_overlay_cmds::specs()); // fork(guides-fields-text): Grid overlays
    v
}

/// The id of every command the fork adds: [`specs`] plus the effects registered with upstream's
/// filters (`hr_looks_cmds`, kept there so the Effects menu order stays).
pub fn ids() -> Vec<&'static str> {
    specs().iter().chain(crate::hr_looks_cmds::specs().iter()).map(|c| c.id).collect()
}
