//! fork(menus-prompts): the unsaved-changes prompt as a small menu (UPSTREAM.md › Save prompt as a menu).
//!
//! Magnus picked version "A · Menu" from the prototype: the file's thumbnail and the question on
//! top, then the answers as menu rows with their key on the right (Save lit, Save All when several
//! files are left, Don't Save, a divider, Cancel). Opened from a tab's × or the window's ×, it
//! hangs right under the pointer with a notch pointing at it; otherwise it is centred.

use egui::{Color32, Id, Key, Modifiers, Pos2, Rect, Sense, Vec2};

use crate::dialogs::hr_menu_prompt::{self as menu, Hint, Look};
use crate::theme::Tokens;

/// The answer picked in the popover.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Pick {
    Save,
    SaveAll,
    Discard,
    Cancel,
}

/// What the popover shows.
pub(super) struct View {
    /// "Save “Untitled-1”?" (or the Revert question).
    pub title: String,
    pub subtitle: String,
    pub reverts: bool,
    /// More than one document is left to ask about: Save All is offered.
    pub offer_all: bool,
    /// Documents left to ask about, this one included.
    pub remaining: usize,
    /// Put keyboard focus on the default answer (each question's first frame).
    pub focus: bool,
    /// Hang under this point (the × that was clicked) instead of centring.
    pub at: Option<Pos2>,
    /// The document's thumbnail and its size in pixels.
    pub thumb: Option<(egui::TextureId, Vec2)>,
}

const WIDTH: f32 = 264.0;

struct Row {
    pick: Pick,
    label: String,
    icon: &'static str,
    hint: Hint,
    look: Look,
    /// A divider is drawn above this row.
    divider: bool,
}

fn rows(v: &View) -> Vec<Row> {
    let row = |pick, label: String, icon, hint, look, divider| Row { pick, label, icon, hint, look, divider };
    if v.reverts {
        return vec![
            row(Pick::Discard, tl!("Revert").to_string(), "rotate-ccw", Hint::Text("R"), Look::Primary { danger: true }, false),
            row(Pick::Cancel, tl!("Cancel").to_string(), "x", Hint::Text("Esc"), Look::Plain, true),
        ];
    }
    let mut v2 = vec![row(Pick::Save, tl!("Save").to_string(), "save", Hint::Enter, Look::Primary { danger: false }, false)];
    if v.offer_all {
        let label = crate::i18n::fmt(tl!("Save All ({n})"), &[("n", &v.remaining.to_string())]);
        v2.push(row(Pick::SaveAll, label, "save-all", Hint::Text("A"), Look::Plain, false));
    }
    v2.push(row(Pick::Discard, tl!("Don't Save").to_string(), "trash", Hint::Text("D"), Look::Danger, false));
    v2.push(row(Pick::Cancel, tl!("Cancel").to_string(), "x", Hint::Text("Esc"), Look::Plain, true));
    v2
}

/// The letter keys, answered bare: S (and Y) Save, D (and N) Don't Save, A Save All, C Cancel;
/// R for Revert. macOS also takes ⌘D for Don't Save, as Photoshop's prompt does (#11282).
/// Enter and Esc are handled by the caller and the modal.
pub(super) fn keys(ctx: &egui::Context, v: &View, mac: bool) -> Option<Pick> {
    let none = Modifiers::NONE;
    ctx.input_mut(|i| {
        if v.reverts {
            if i.consume_key(none, Key::R) {
                return Some(Pick::Discard);
            }
            return i.consume_key(none, Key::C).then_some(Pick::Cancel);
        }
        if i.consume_key(none, Key::S) || i.consume_key(none, Key::Y) {
            Some(Pick::Save)
        } else if i.consume_key(none, Key::D) || i.consume_key(none, Key::N) || (mac && i.consume_key(Modifiers::COMMAND, Key::D)) {
            Some(Pick::Discard)
        } else if v.offer_all && i.consume_key(none, Key::A) {
            Some(Pick::SaveAll)
        } else if i.consume_key(none, Key::C) {
            Some(Pick::Cancel)
        } else {
            None
        }
    })
}

/// Draws the popover. Returns the row clicked (or pressed with Enter/Space while focused) and
/// whether the modal asks to close (Esc or a click outside it: Cancel).
pub(super) fn show(ctx: &egui::Context, v: &View) -> (Option<Pick>, bool) {
    let t = Tokens::get(ctx);
    let id = Id::unique("discard-prompt");
    let area = match v.at {
        Some(p) => egui::Area::new(id)
            .kind(egui::UiKind::Modal)
            .sense(Sense::hover())
            .order(egui::Order::Foreground)
            .interactable(true)
            .fixed_pos(menu::hang_pos(ctx, p, WIDTH))
            .constrain(true),
        None => egui::Modal::default_area(id),
    };
    // Hanging under the × it reads as a menu: nothing behind it dims. Centred it dims a little.
    let backdrop = if v.at.is_some() { Color32::TRANSPARENT } else { Color32::from_black_alpha(60) };
    let modal = egui::Modal::new(id).area(area).frame(menu::frame(&t)).backdrop_color(backdrop).show(ctx, |ui| body(ui, v, &t));
    let (pick, inner) = modal.inner;
    if let Some(p) = v.at {
        menu::paint_notch(ctx, modal.response.layer_id, inner, p.x, &t);
    }
    (pick, modal.should_close())
}

/// The header and rows; returns the row picked and the content's rect.
fn body(ui: &mut egui::Ui, v: &View, t: &Tokens) -> (Option<Pick>, Rect) {
    let w = WIDTH - 2.0 * menu::PAD;
    ui.set_width(w);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    menu::header(ui, w, v.thumb, Some("file"), &v.title, &v.subtitle, t);
    // Explicit ids, so the default row can tell whether another row has the focus.
    let rows = rows(v);
    let ids: Vec<Id> = (0..rows.len()).map(|i| Id::unique(("discard-prompt-row", i))).collect();
    let focused = ui.memory(|m| m.focused());
    let quiet = focused.is_some_and(|f| ids.iter().skip(1).any(|&id| id == f));
    let mut pick = None;
    for (row, &id) in rows.iter().zip(&ids) {
        if row.divider {
            menu::divider(ui, w, t);
        }
        let resp = menu::row(ui, id, w, row.icon, &row.label, None, row.hint, row.look, quiet, t);
        if v.focus && matches!(row.look, Look::Primary { .. }) {
            resp.request_focus();
        }
        if resp.clicked() {
            pick = Some(row.pick);
        }
    }
    (pick, ui.min_rect())
}
