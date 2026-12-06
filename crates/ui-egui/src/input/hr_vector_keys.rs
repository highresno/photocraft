//! fork: Illustrator's tool keys in Vector mode (UPSTREAM.md › Illustrator-style vector tools).
//! With the toolbar switched to Vector, these letters pick the tools Illustrator puts on them, so
//! years of muscle memory carry over; every other key keeps its Photoshop meaning, and Pixel mode
//! is unchanged. A tool whose key was changed in Edit › Keyboard Shortcuts keeps the user's key.

use egui::{Key, Modifiers};

use crate::PhotocraftApp;
use crate::state::Tool;

/// (modifiers, key, tool). ⇧ variants come first: a plain key also matches with ⇧ held.
const KEYS: &[(Modifiers, Key, Tool)] = &[
    (Modifiers::SHIFT, Key::C, Tool::ConvertPoint),
    (Modifiers::SHIFT, Key::E, Tool::VectorEraser),
    (Modifiers::SHIFT, Key::O, Tool::Artboard),
    (Modifiers::NONE, Key::V, Tool::Move),
    (Modifiers::NONE, Key::A, Tool::DirectSelection),
    (Modifiers::NONE, Key::P, Tool::Pen),
    (Modifiers::NONE, Key::N, Tool::VectorPencil),
    (Modifiers::NONE, Key::C, Tool::Scissors),
    (Modifiers::NONE, Key::R, Tool::Rotate),
    (Modifiers::NONE, Key::O, Tool::Reflect),
    (Modifiers::NONE, Key::S, Tool::Scale),
    (Modifiers::NONE, Key::M, Tool::Rectangle),
    (Modifiers::NONE, Key::L, Tool::EllipseShape),
    (Modifiers::NONE, Key::Backslash, Tool::Line),
    (Modifiers::NONE, Key::Plus, Tool::AddAnchorPoint),
    (Modifiers::NONE, Key::Equals, Tool::AddAnchorPoint),
    (Modifiers::NONE, Key::Minus, Tool::DeleteAnchorPoint),
    (Modifiers::NONE, Key::T, Tool::Type),
];

/// Picks a tool from an Illustrator key in Vector mode. True when a key was used.
pub(crate) fn handle(app: &mut PhotocraftApp, ctx: &egui::Context) -> bool {
    if !app.ui.tool_options.hr_vector_toolbar || ctx.input(|i| i.modifiers.alt || i.modifiers.command || i.modifiers.ctrl) {
        return false;
    }
    for &(mods, key, tool) in KEYS {
        if !crate::tool_shortcuts::uses_default(app, tool) {
            continue;
        }
        if ctx.input_mut(|i| i.consume_key(mods, key)) {
            if app.ui.tool != tool {
                crate::type_path_placement::cancel(app);
            }
            crate::tool_memory::select(app, tool);
            app.ui.remember_group_tool(tool);
            crate::input::hr_tool_cycle::show_badge(ctx, tool);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_picks_a_tool_on_the_vector_toolbar_or_its_flyouts() {
        for &(_, _, tool) in KEYS {
            assert!(crate::panels::hr_vector_toolbar::in_vector_set(tool), "{tool:?} is not on the Vector toolbar");
        }
    }
}
