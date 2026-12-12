//! fork(menus-prompts): the unsaved-changes prompt as a small menu (UPSTREAM.md › Save prompt as a menu).
//!
//! Magnus picked version "A · Menu" from the prototype: the file's thumbnail and the question on
//! top, then the answers as menu rows with their key on the right (Save lit, Save All when several
//! files are left, Don't Save, a divider, Cancel). Opened from a tab's × or the window's ×, it
//! hangs right under the pointer with a notch pointing at it; otherwise it is centred.

use egui::{Id, Key, Modifiers, Pos2, Vec2};

use crate::dialogs::hr_menu_prompt::{self as menu, CardPlace, CardRow, Hint, Look};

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

/// The rows, the default first, with their letter keys: S (and Y) Save, D (and N) Don't Save,
/// A Save All, C Cancel; R for Revert. macOS also takes ⌘D for Don't Save, as Photoshop's prompt
/// does (#11282).
fn rows(v: &View, mac: bool) -> Vec<(Pick, CardRow)> {
    let cancel = CardRow::new("x", tl!("Cancel"), Hint::Text("Esc"), Look::Plain).key(Key::C).divider();
    if v.reverts {
        let revert = CardRow::new("rotate-ccw", tl!("Revert"), Hint::Text("R"), Look::Primary { danger: true }).key(Key::R);
        return vec![(Pick::Discard, revert), (Pick::Cancel, cancel)];
    }
    let mut rows = vec![(Pick::Save, CardRow::new("save", tl!("Save"), Hint::Enter, Look::Primary { danger: false }).key(Key::S).key(Key::Y))];
    if v.offer_all {
        let label = crate::i18n::fmt(tl!("Save All ({n})"), &[("n", &v.remaining.to_string())]);
        rows.push((Pick::SaveAll, CardRow::new("save-all", label, Hint::Text("A"), Look::Plain).key(Key::A)));
    }
    let mut discard = CardRow::new("trash", tl!("Don't Save"), Hint::Text("D"), Look::Danger).key(Key::D).key(Key::N);
    if mac {
        discard = discard.key_with(Modifiers::COMMAND, Key::D);
    }
    rows.push((Pick::Discard, discard));
    rows.push((Pick::Cancel, cancel));
    rows
}

/// Draws the popover and returns the answer, if one was given this frame: a row clicked, its
/// key, Enter for the default, or Esc / a click outside for Cancel.
pub(super) fn ask(ctx: &egui::Context, v: &View, mac: bool) -> Option<Pick> {
    let rows = rows(v, mac);
    let (picks, cards): (Vec<Pick>, Vec<CardRow>) = rows.into_iter().unzip();
    // Centred it dims a little; hanging under the × it does not.
    let place = CardPlace { id: Id::unique("discard-prompt"), width: WIDTH, at: v.at, dim: true, interactive: true, focus: v.focus };
    let t = crate::theme::Tokens::get(ctx);
    let answer = menu::card(ctx, &place, &cards, None, |ui, w| menu::header(ui, w, v.thumb, Some("file"), &v.title, &v.subtitle, &t));
    if answer.cancel {
        return Some(Pick::Cancel);
    }
    answer.row.and_then(|i| picks.get(i).copied())
}
