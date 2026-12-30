//! fork(toolbar): what Magnus had removed: Slice, Slice Select, Count and the measurement
//! commands (UPSTREAM.md › Fixes from the full app test), and the original's Timeline, video
//! layers and video export (UPSTREAM.md › No animation).
//!
//! The engine keeps its commands, so files and actions that use them still open and run. Here they
//! leave everything a person sees: the toolbars and the tool list ([`tool`]), the menus and with
//! them Keyboard Shortcuts and Search ([`command`]). The Ruler tool stays, with Straighten Layer.

use crate::menus::MenuItem;
use crate::state::Tool;

/// The tools no toolbar, tool list, shortcut list or Search shows.
pub(crate) const TOOLS: [Tool; 3] = [Tool::Slice, Tool::SliceSelect, Tool::Count];

/// Whether `t` is a removed tool.
pub(crate) fn tool(t: Tool) -> bool {
    TOOLS.contains(&t)
}

/// Every tool a person can pick.
pub(crate) fn kept_tools() -> impl Iterator<Item = Tool> {
    Tool::ALL.into_iter().filter(|t| !tool(*t))
}

/// Whether the menu command `id` belongs to a removed tool.
pub(crate) fn command(id: &str) -> bool {
    id.starts_with("image.analysis.")
        || id.starts_with("layer.videoLayers.")
        || matches!(
            id,
            "layer.newLayerBasedSlice"
                | "view.show.count"
                | "view.show.slices"
                | "view.snapTo.slices"
                | "view.lockSlices"
                | "view.clearSlices"
                | "window.panel.measurementLog"
                | "window.panel.timeline"
                | "window.workspace.motion"
                | "file.export.renderVideo"
                | "file.import.videoFramesToLayers"
                | "edit.purge.videoCache"
                | "layer.rasterize.video"
        )
}

/// Takes the removed tools' commands out of the menus, with the separators they leave behind.
pub(crate) fn strip_menus(items: &mut Vec<MenuItem>) {
    items.retain(|i| !command(&i.id));
    crate::menus::hr_adjust_menu::tidy_separators(items);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Upstream can add a slice, measurement or video command: it must not come back by itself.
    #[test]
    fn no_menu_or_toolbar_shows_a_removed_tool() {
        let app = crate::PhotocraftApp::new(photocraft_engine::Session::new(), Default::default());
        for i in crate::menus::menu_items(&app) {
            // "Show Measurements in Pixels" is the px/mm switch, not a measurement tool.
            if crate::hr_units::from_command(&i.id).is_some() {
                continue;
            }
            let l = i.label.to_lowercase();
            assert!(!l.contains("video") && !l.contains("timeline"), "{} is back in the menus", i.id);
            assert!(!l.contains("slice") && !l.contains("measurement") && !l.contains("count tool"), "{} is back in the menus", i.id);
        }
        for section in [crate::panels::toolbar::TOOL_SECTIONS, crate::panels::hr_vector_toolbar::VECTOR_SECTIONS] {
            assert!(section.iter().flat_map(|s| s.iter()).flat_map(|slot| slot.iter()).all(|t| !tool(*t)));
        }
    }
}
