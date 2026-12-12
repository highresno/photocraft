//! fork(search-names): Ctrl+Space (⌘Space on a Mac) tapped opens Search (UPSTREAM.md › Search on Ctrl+Space).
//!
//! The same key held is Photoshop's temporary Zoom In (`hold_keys`), so the key can't be an
//! ordinary shortcut: that would open Search on every zoom. Instead a tap opens it: the key went
//! down and came up again quickly, with no click, drag or scroll in between. Held while clicking
//! or dragging, it still zooms. Edit › Search shows the key in the menu; `shortcut_dispatch`
//! leaves it to this module ([`owns_key`]).

use egui::{Event, KeyboardShortcut};

use crate::PhotocraftApp;

/// The default key, also written in `menu_catalog.rs` and `shell_commands.rs`.
pub const DEFAULT: &str = "Cmd+Space";

/// A press longer than this is a hold (the zoom), not a tap.
const TAP_SECONDS: f64 = 0.5;

#[derive(Clone, Copy, Default)]
struct Armed {
    at: f64,
    used: bool,
}

fn armed_id() -> egui::Id {
    egui::Id::unique("hr-search-tap")
}

/// Search's key in effect (Keyboard Shortcuts overrides on top of [`DEFAULT`]).
fn search_key(app: &PhotocraftApp) -> Option<KeyboardShortcut> {
    crate::shortcuts::parse(app.session.prefs().shortcut("edit.search", Some(DEFAULT))?)
}

/// Is Search's key one a held temporary tool also uses (so a tap, not a press, opens Search)?
pub fn owns_key(app: &PhotocraftApp, sc: &KeyboardShortcut) -> bool {
    search_key(app).is_some_and(|s| s == *sc)
        && [crate::hold_keys::Temporary::Hand, crate::hold_keys::Temporary::ZoomIn, crate::hold_keys::Temporary::ZoomOut]
            .into_iter()
            .any(|t| crate::hold_keys::binding(app, t).is_some_and(|b| b.logical_key == sc.logical_key))
}

/// Watch this frame's input for a tap of Search's key, and toggle Search on one. Reads events
/// only; consumes nothing, so the held zoom keeps working.
pub fn tick(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(sc) = search_key(app) else { return };
    if !owns_key(app, &sc) {
        return;
    }
    let mut armed: Option<Armed> = ctx.data(|d| d.get_temp(armed_id()));
    let mut tapped = false;
    ctx.input(|i| {
        for e in &i.events {
            match e {
                Event::Key { key, pressed: true, repeat: false, modifiers, .. } if *key == sc.logical_key => {
                    armed = (modifiers.command == sc.modifiers.command && modifiers.alt == sc.modifiers.alt && modifiers.shift == sc.modifiers.shift)
                        .then_some(Armed { at: i.time, used: false });
                }
                Event::Key { key, pressed: false, .. } if *key == sc.logical_key => {
                    if let Some(a) = armed.take() {
                        tapped |= !a.used && i.time - a.at <= TAP_SECONDS;
                    }
                }
                Event::PointerButton { pressed: true, .. } | Event::MouseWheel { .. } | Event::Zoom(_) => {
                    if let Some(a) = armed.as_mut() {
                        a.used = true;
                    }
                }
                Event::Key { key, pressed: true, .. } if *key != sc.logical_key => {
                    // Another key while held (Alt for Zoom Out, a shortcut): not a tap.
                    if let Some(a) = armed.as_mut() {
                        a.used = true;
                    }
                }
                _ => {}
            }
        }
        if i.pointer.primary_down()
            && let Some(a) = armed.as_mut()
        {
            a.used = true;
        }
    });
    ctx.data_mut(|d| match armed {
        Some(a) => _ = d.insert_temp(armed_id(), a),
        None => _ = d.remove_temp::<Armed>(armed_id()),
    });
    if tapped && (app.ui.palette_open || app.ui.dialogs.is_empty()) {
        app.ui.palette_open = !app.ui.palette_open;
    }
}

/// Where Search opens: at the mouse pointer, remembered when it opens, kept on screen. `None`
/// (the pointer outside the window) keeps the original spot.
pub fn anchor(ctx: &egui::Context, screen: egui::Rect, width: f32, opened: bool) -> Option<egui::Pos2> {
    let id = egui::Id::unique("hr-search-anchor");
    if opened {
        let p = ctx.input(|i| i.pointer.latest_pos()).filter(|p| screen.contains(*p));
        ctx.data_mut(|d| match p {
            Some(p) => _ = d.insert_temp(id, p),
            None => _ = d.remove_temp::<egui::Pos2>(id),
        });
    }
    let p: egui::Pos2 = ctx.data(|d| d.get_temp(id))?;
    // The box with its full list of results is about 470 points tall.
    const HEIGHT: f32 = 470.0;
    const MARGIN: f32 = 8.0;
    let half = width / 2.0 + 10.0;
    let x = p.x.clamp(screen.left() + half + MARGIN, (screen.right() - half - MARGIN).max(screen.left() + half + MARGIN));
    // The search field (about 21 points down from the box's top) sits on the pointer.
    let y = (p.y - 21.0).clamp(screen.top() + MARGIN, (screen.bottom() - HEIGHT - MARGIN).max(screen.top() + MARGIN));
    Some(egui::pos2(x, y))
}
