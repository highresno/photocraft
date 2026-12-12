//! fork(toolbar): Next / Previous Tool in Group, and mouse buttons 4 and 5 as shortcuts (UPSTREAM.md ›
//! Cycle tools with mouse buttons). The badge by the pointer was removed 2026-12-09 (Magnus).
//!
//! A "group" is a toolbar slot (its flyout), so tools without a letter (Blur, Sharpen, Smudge)
//! cycle too. Tools hidden in Edit › Toolbar are skipped.
//!
//! Mouse buttons can't be egui `KeyboardShortcut`s, so they are bound by name (`Mouse4` = Back,
//! `Mouse5` = Forward, with any modifiers: `Shift+Mouse4`) and dispatched here, outside the key
//! table. Their defaults live in [`DEFAULTS`] rather than `shell_commands.rs`, whose defaults must
//! parse as keys.

use egui::{Event, Modifiers, PointerButton};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::state::Tool;

pub const NEXT: &str = "tool.nextInGroup";
pub const PREVIOUS: &str = "tool.previousInGroup";

/// Default bindings that are mouse buttons: Back cycles forward, so it works out of the box.
pub const DEFAULTS: &[(&str, &str)] = &[(NEXT, "Mouse4")];

/// Is `id` one of this module's commands?
pub fn handles(id: &str) -> bool {
    id == NEXT || id == PREVIOUS
}

/// A mouse-button default of command `id`.
pub fn default(id: &str) -> Option<&'static str> {
    DEFAULTS.iter().find(|d| d.0 == id).map(|d| d.1)
}

/// Readable name of a mouse button binding, for menus and the Keyboard Shortcuts list.
pub fn pretty_button(key: &str) -> Option<&'static str> {
    match key {
        "Mouse4" => Some("Mouse 4 (Back)"),
        "Mouse5" => Some("Mouse 5 (Forward)"),
        _ => None,
    }
}

/// Shortcut text of a mouse button press (`Shift+Mouse4`); `None` for buttons other than 4 and 5.
pub fn button_text(button: PointerButton, m: Modifiers) -> Option<String> {
    let name = match button {
        PointerButton::Extra1 => "Mouse4",
        PointerButton::Extra2 => "Mouse5",
        _ => return None,
    };
    let mut parts = Vec::new();
    if m.command || m.mac_cmd {
        parts.push("Cmd");
    }
    if m.ctrl && !m.command {
        parts.push("Ctrl");
    }
    if m.alt {
        parts.push("Alt");
    }
    if m.shift {
        parts.push("Shift");
    }
    parts.push(name);
    photocraft_engine::prefs::normalize_shortcut(&parts.join("+"))
}

/// The first mouse button 4 or 5 press in this frame's input, as shortcut text (for the
/// Keyboard Shortcuts field that records a key).
pub fn pressed_button(i: &egui::InputState) -> Option<String> {
    i.events.iter().find_map(|e| match e {
        Event::PointerButton { button, pressed: true, modifiers, .. } => button_text(*button, *modifiers),
        _ => None,
    })
}

/// The command bound to mouse binding `sc`: the user's own assignment first, else a default the
/// user hasn't changed.
fn owner(app: &PhotocraftApp, sc: &str) -> Option<String> {
    let prefs = app.session.prefs();
    let normal = |s: &str| photocraft_engine::prefs::normalize_shortcut(s);
    prefs
        .shortcuts
        .iter()
        .find(|(id, s)| !crate::hold_keys::is_temporary(id) && normal(s).as_deref() == Some(sc))
        .map(|(id, _)| id.clone())
        .or_else(|| DEFAULTS.iter().find(|(id, d)| *d == sc && !prefs.shortcuts.contains_key(*id)).map(|(id, _)| (*id).to_string()))
}

/// Run the commands bound to this frame's mouse button 4 / 5 presses. True when one ran.
pub fn dispatch_buttons(app: &mut PhotocraftApp, ctx: &egui::Context) -> bool {
    let presses: Vec<String> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                Event::PointerButton { button, pressed: true, modifiers, .. } => button_text(*button, *modifiers),
                _ => None,
            })
            .collect()
    });
    let mut ran = false;
    for sc in presses {
        if let Some(id) = owner(app, &sc) {
            crate::shortcut_dispatch::dispatch(app, ctx, &id);
            ran = true;
        }
    }
    ran
}

/// The visible tools of the toolbar slot holding `tool`, in flyout order. A tool the current
/// toolbar doesn't show (a marquee picked with M in Vector mode) cycles through its Pixel toolbar
/// slot, so the same shortcut works in both modes.
fn slot_of(app: &PhotocraftApp, tool: Tool) -> Option<Vec<Tool>> {
    crate::panels::hr_vector_toolbar::visible_slot(app, tool).or_else(|| crate::panels::hr_vector_toolbar::pixel_slot(app, tool))
}

/// The tool after (or before) `from` in its toolbar slot, wrapping; `from` itself when the slot
/// holds only it, `None` when it isn't in the toolbar.
pub fn step_tool(app: &PhotocraftApp, from: Tool, forward: bool) -> Option<Tool> {
    let slot = slot_of(app, from)?;
    let n = slot.len();
    let i = slot.iter().position(|t| *t == from)?;
    let next = if forward { i.checked_add(1)? % n } else { i.checked_add(n)?.checked_sub(1)? % n };
    slot.get(next).copied()
}

/// Next / Previous Tool in Group.
pub fn run(app: &mut PhotocraftApp, ctx: &egui::Context, id: &str) -> Result<Value, String> {
    let from = app.ui.tool;
    let next = step_tool(app, from, id == NEXT).ok_or("the active tool is not in the toolbar")?;
    if next != from {
        crate::tool_memory::select(app, next);
    }
    super::hr_tool_flash::note(ctx, next); // fork(toolbar): UPSTREAM.md › Tool letters follow the toolbar
    Ok(json!({ "tool": next }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> PhotocraftApp {
        PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default())
    }

    #[test]
    fn next_and_previous_walk_the_toolbar_slot_and_wrap() {
        let app = app();
        assert_eq!(step_tool(&app, Tool::Lasso, true), Some(Tool::PolygonLasso));
        assert_eq!(step_tool(&app, Tool::MagneticLasso, true), Some(Tool::Lasso));
        assert_eq!(step_tool(&app, Tool::Lasso, false), Some(Tool::MagneticLasso));
        assert_eq!(step_tool(&app, Tool::Blur, true), Some(Tool::Sharpen), "tools without a letter cycle too");
        assert_eq!(step_tool(&app, Tool::Zoom, true), Some(Tool::Zoom), "a slot of one stays put");
    }

    #[test]
    fn hidden_tools_are_skipped() {
        let mut app = app();
        app.session.edit_prefs(|p| p.toolbar.hidden = vec!["PolygonLasso".into()]);
        assert_eq!(step_tool(&app, Tool::Lasso, true), Some(Tool::MagneticLasso));
    }

    #[test]
    fn vector_mode_still_cycles_a_tool_its_toolbar_hides() {
        let mut app = app();
        crate::panels::hr_vector_toolbar::set_mode(&mut app, true);
        assert!(!crate::panels::hr_vector_toolbar::in_vector_set(Tool::RectMarquee));
        assert_eq!(step_tool(&app, Tool::RectMarquee, true), Some(Tool::EllipseMarquee));
    }

    #[test]
    fn mouse_buttons_have_names_and_back_cycles_by_default() {
        assert_eq!(button_text(PointerButton::Extra1, Modifiers::NONE).as_deref(), Some("Mouse4"));
        assert_eq!(button_text(PointerButton::Extra2, Modifiers::SHIFT).as_deref(), Some("Shift+Mouse5"));
        assert_eq!(button_text(PointerButton::Primary, Modifiers::NONE), None);
        let mut app = app();
        assert_eq!(owner(&app, "Mouse4").as_deref(), Some(NEXT));
        app.session.edit_prefs(|p| {
            p.shortcuts.insert(NEXT.into(), String::new());
            p.shortcuts.insert(PREVIOUS.into(), "Mouse5".into());
        });
        assert_eq!(owner(&app, "Mouse4"), None, "removed in Keyboard Shortcuts");
        assert_eq!(owner(&app, "Mouse5").as_deref(), Some(PREVIOUS));
    }
}
