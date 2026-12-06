//! fork: Next / Previous Tool in Group, mouse buttons 4 and 5 as shortcuts, and a badge by the
//! pointer naming the tool a cycle picked (UPSTREAM.md › Cycle tools with mouse buttons).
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
use crate::theme::Tokens;

pub const NEXT: &str = "tool.nextInGroup";
pub const PREVIOUS: &str = "tool.previousInGroup";

/// Default bindings that are mouse buttons: Back cycles forward, so it works out of the box.
pub const DEFAULTS: &[(&str, &str)] = &[(NEXT, "Mouse4")];

/// How long the badge stays when the tool isn't used.
const BADGE_SECONDS: f64 = 2.0;
/// The last part of that, fading out.
const FADE_SECONDS: f64 = 0.3;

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
        show_badge(ctx, next);
    }
    Ok(json!({ "tool": next }))
}

#[derive(Clone, Copy)]
struct Badge {
    tool: Tool,
    at: f64,
}

fn badge_id() -> egui::Id {
    egui::Id::unique("hr-tool-cycle-badge")
}

/// Show `tool`'s icon and name by the pointer for a moment.
pub fn show_badge(ctx: &egui::Context, tool: Tool) {
    let at = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(badge_id(), Badge { tool, at }));
    ctx.request_repaint();
}

/// Draw the badge, if one is showing. It goes after [`BADGE_SECONDS`], as soon as the tool is
/// used (any press on the canvas), or when another tool is picked.
pub fn paint(app: &PhotocraftApp, ctx: &egui::Context) {
    let Some(badge) = ctx.data(|d| d.get_temp::<Badge>(badge_id())) else { return };
    let (now, pressed, pos) = ctx.input(|i| (i.time, i.pointer.primary_down() || i.pointer.any_pressed(), i.pointer.latest_pos()));
    let age = now - badge.at;
    if !(0.0..BADGE_SECONDS).contains(&age) || pressed || app.ui.tool != badge.tool {
        ctx.data_mut(|d| d.remove::<Badge>(badge_id()));
        return;
    }
    let Some(pos) = pos else { return };
    let fade = ((BADGE_SECONDS - age) / FADE_SECONDS).clamp(0.0, 1.0) as f32;
    let t = Tokens::get(ctx);
    egui::Area::new(egui::Id::unique("hr-tool-cycle-badge-area")).order(egui::Order::Tooltip).fixed_pos(pos + egui::vec2(18.0, 18.0)).interactable(false).show(
        ctx,
        |ui| {
            ui.set_opacity(fade);
            egui::Frame::new()
                .fill(t.card)
                .stroke(egui::Stroke::new(1.0, t.card_border))
                .corner_radius(t.radius)
                .inner_margin(egui::Margin::symmetric(8, 5))
                .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 8, spread: 0, color: t.shadow })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                        crate::icons::paint(ui, rect, crate::icons::tool_icon(badge.tool), 16.0, t.text);
                        ui.label(egui::RichText::new(tl!(badge.tool.label())).color(t.text).size(12.5));
                    });
                });
        },
    );
    ctx.request_repaint_after(std::time::Duration::from_millis(30));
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
