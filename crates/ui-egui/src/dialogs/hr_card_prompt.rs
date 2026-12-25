//! fork(menus-prompts): the small yes/no questions drawn like the save prompt (UPSTREAM.md ›
//! Prompts as menu cards): a mask dropped on the trash, Delete Anchor Point on a live shape,
//! Save's "Replace?" questions (file changed on disk, name changed) and the Rasterize question
//! (painting or a filter on a type, vector, smart object or fill layer). Delete Layer has no card:
//! the Layers panel deletes without asking (docs/fork/layers-panel.md), so upstream's prompt is
//! never opened.
//!
//! They stay ordinary dialogs in the UI state (`ui.inspect`, `ui.dialog.set`, `ui.dialog.confirm`
//! and `ui.dialog.cancel` work as before, through each prompt's own `confirm`); only the window is
//! replaced by an `hr_menu_prompt` card in the middle of the window: a header with the question,
//! the answers as menu rows with their key, and "Don't show again" where the prompt had it. Like
//! every other dialog it is modal: nothing behind it takes clicks, and a click outside cancels it
//! (as on the save prompt).

use serde_json::{Map, Value, json};

use super::hr_menu_prompt::{self as menu, Hint, Look};
use crate::PhotocraftApp;
use crate::state::Dialog;

const WIDTH: f32 = 320.0;

/// What a row does.
#[derive(Clone, Copy, PartialEq)]
enum Answer {
    /// OK, after setting `choice` (when given) in the fields.
    Confirm(Option<&'static str>),
    Cancel,
}

struct Row {
    icon: &'static str,
    label: &'static str,
    hint: Hint,
    look: Look,
    key: Option<egui::Key>,
    answer: Answer,
}

struct Card {
    /// The card's title, when it isn't the dialog's own.
    title: Option<&'static str>,
    icon: &'static str,
    question: String,
    detail: Option<String>,
    rows: Vec<Row>,
    /// Shows "Don't show again", kept in the fields' `skip`.
    skip: bool,
}

fn cancel(label: &'static str) -> Row {
    Row { icon: "x", label, hint: Hint::Text("Esc"), look: Look::Plain, key: None, answer: Answer::Cancel }
}

fn message(fields: &Map<String, Value>) -> String {
    fields.get("message").and_then(Value::as_str).unwrap_or_default().to_string()
}

/// The card for a dialog this module draws, `None` for every other dialog.
fn card(fields: &Map<String, Value>) -> Option<Card> {
    if super::mask_trash_prompt::owns(fields) {
        if super::mask_trash_prompt::is_vector(fields) {
            let delete =
                Row { icon: "trash", label: tl!("Delete"), hint: Hint::Enter, look: Look::Primary { danger: true }, key: None, answer: Answer::Confirm(None) };
            return Some(Card {
                title: None,
                icon: "trash",
                question: tl!("Delete the vector mask?").into(),
                detail: None,
                rows: vec![delete, cancel(tl!("Cancel"))],
                skip: false,
            });
        }
        let can_apply = super::mask_trash_prompt::can_apply(fields);
        let mut rows = Vec::new();
        if can_apply {
            rows.push(Row {
                icon: "check",
                label: tl!("Apply"),
                hint: Hint::Enter,
                look: Look::Primary { danger: false },
                key: None,
                answer: Answer::Confirm(Some("apply")),
            });
        }
        let look = if can_apply { Look::Danger } else { Look::Primary { danger: true } };
        let hint = if can_apply { Hint::Text("D") } else { Hint::Enter };
        rows.push(Row { icon: "trash", label: tl!("Delete"), hint, look, key: can_apply.then_some(egui::Key::D), answer: Answer::Confirm(Some("delete")) });
        rows.push(cancel(tl!("Cancel")));
        return Some(Card { title: None, icon: "trash", question: tl!("Apply mask to layer before removing?").into(), detail: None, rows, skip: false });
    }
    if super::live_shape_prompt::owns(fields) {
        let yes = Row { icon: "check", label: tl!("Yes"), hint: Hint::Enter, look: Look::Primary { danger: false }, key: None, answer: Answer::Confirm(None) };
        return Some(Card {
            title: None,
            icon: "pen-delete-anchor",
            question: tl!("This operation will turn a live shape into a regular path. Continue?").into(),
            detail: None,
            rows: vec![yes, cancel(tl!("No"))],
            skip: true,
        });
    }
    // fork(colour): the Swatches panel's Delete Folder.
    if super::hr_swatch_pick::owns_delete_folder(fields) {
        let delete = Row {
            icon: "trash",
            label: tl!("Delete Folder"),
            hint: Hint::Enter,
            look: Look::Primary { danger: true },
            key: None,
            answer: Answer::Confirm(None),
        };
        let detail = fields.get("detail").and_then(Value::as_str).map(str::to_string);
        return Some(Card { title: None, icon: "trash", question: message(fields), detail, rows: vec![delete, cancel(tl!("Cancel"))], skip: false });
    }
    if super::rasterize_prompt::owns(fields) {
        return Some(rasterize_card(fields));
    }
    let replace =
        || Row { icon: "check", label: tl!("Replace"), hint: Hint::Enter, look: Look::Primary { danger: true }, key: None, answer: Answer::Confirm(None) };
    if super::disk_change_prompt::owns(fields) {
        let detail = tl!("Replace it with this document, or cancel and use File › Save As to keep both.").to_string();
        return Some(Card {
            title: None,
            icon: "file",
            question: message(fields),
            detail: Some(detail),
            rows: vec![replace(), cancel(tl!("Cancel"))],
            skip: false,
        });
    }
    // fork(smart-objects-io): a file that can't hold the whole document.
    if super::hr_save_loss_prompt::owns(fields) {
        let imagine = Row {
            icon: "save",
            label: tl!("Save as Imagine File"),
            hint: Hint::Enter,
            look: Look::Primary { danger: false },
            key: None,
            answer: Answer::Confirm(Some("imagine")),
        };
        let anyway = Row {
            icon: "file",
            label: tl!("Save Anyway"),
            hint: Hint::Text("A"),
            look: Look::Danger,
            key: Some(egui::Key::A),
            answer: Answer::Confirm(Some("anyway")),
        };
        let detail = fields.get("detail").and_then(Value::as_str).map(str::to_string);
        return Some(Card {
            title: None,
            icon: "triangle-alert",
            question: message(fields),
            detail,
            rows: vec![imagine, anyway, cancel(tl!("Cancel"))],
            skip: false,
        });
    }
    if super::replace_prompt::owns(fields) {
        let detail = fields.get("detail").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        return Some(Card { title: None, icon: "file", question: message(fields), detail, rows: vec![replace(), cancel(tl!("Cancel"))], skip: false });
    }
    None
}

/// The rasterize question (a painting tool or a filter on a type, vector, smart object or fill
/// layer). A filter may also offer Convert to Smart Object, which is the default on vector layers.
fn rasterize_card(fields: &Map<String, Value>) -> Card {
    let rasterize = |primary: bool| Row {
        icon: "brush",
        label: tl!("Rasterize"),
        hint: if primary { Hint::Enter } else { Hint::Text("R") },
        look: if primary { Look::Primary { danger: false } } else { Look::Plain },
        key: (!primary).then_some(egui::Key::R),
        answer: Answer::Confirm(Some("rasterize")),
    };
    let convert = |primary: bool| Row {
        icon: "layers",
        label: tl!("Convert to Smart Object"),
        hint: if primary { Hint::Enter } else { Hint::Text("S") },
        look: if primary { Look::Primary { danger: false } } else { Look::Plain },
        key: (!primary).then_some(egui::Key::S),
        answer: Answer::Confirm(Some("smartObject")),
    };
    let smart = super::rasterize_prompt::is_filter(fields) && super::rasterize_prompt::offers_smart_object(fields);
    let mut rows = if smart && super::rasterize_prompt::vector_first(fields) {
        vec![convert(true), rasterize(false)]
    } else if smart {
        vec![rasterize(true), convert(false)]
    } else {
        vec![rasterize(true)]
    };
    rows.push(cancel(tl!("Cancel")));
    let text = fields.get("message").and_then(Value::as_str).unwrap_or("This layer must be rasterized before proceeding.");
    Card { title: Some(tl!("Rasterize")), icon: "triangle-alert", question: tl!(text).to_string(), detail: None, rows, skip: false }
}

fn focus_id(d: &Dialog) -> egui::Id {
    egui::Id::unique(("hr-card-prompt-focused", d.id))
}

/// Draws `d` as a card when this module owns it. `None`: not ours, draw the usual window.
/// `Some(outcome)`: drawn; `outcome` is OK (`Some(true)`), Cancel (`Some(false)`) or still open.
/// The card's rect goes into `shown`, so clicks on it don't reach the canvas.
pub(crate) fn show(app: &mut PhotocraftApp, ctx: &egui::Context, d: &Dialog, interactive: bool, shown: &mut Vec<egui::Rect>) -> Option<Option<bool>> {
    let card = card(&d.fields)?;
    let t = crate::theme::Tokens::get(ctx);
    let mut fields = d.fields.clone();
    let focus = interactive && !ctx.data(|m| m.get_temp::<bool>(focus_id(d)).unwrap_or(false));
    let rows: Vec<menu::CardRow> = card
        .rows
        .iter()
        .map(|r| {
            let mut row = menu::CardRow::new(r.icon, r.label, r.hint, r.look);
            if let Some(k) = r.key {
                row = row.key(k);
            }
            if r.answer == Answer::Cancel {
                row = row.divider();
            }
            row
        })
        .collect();
    let mut skip = fields.get("skip").and_then(Value::as_bool).unwrap_or(false);
    let check = card.skip.then(|| menu::CardCheck { value: &mut skip, label: tl!("Don't show again"), hover: None });
    let title = card.title.map_or_else(|| super::display_title(d), str::to_string);
    let place = menu::CardPlace { id: egui::Id::unique(("hr-card-prompt", d.id)), width: WIDTH, at: None, dim: false, interactive, focus };
    let shown_card = menu::card(ctx, &place, &rows, check, |ui, w| {
        // A question too long for the header's one line shows in full under it instead (not also
        // cut short in the header).
        let long = card.question.chars().count() > 44;
        menu::header(ui, w, None, Some(card.icon), &title, if long { "" } else { &card.question }, &t);
        for text in long.then_some(card.question.as_str()).into_iter().chain(card.detail.as_deref()) {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                ui.add_sized(egui::vec2(w - 20.0, 0.0), egui::Label::new(egui::RichText::new(text).size(12.0).color(t.text_dim)).wrap());
            });
            ui.add_space(6.0);
        }
    });
    if card.skip {
        fields.insert("skip".into(), json!(skip));
    }
    if focus {
        ctx.data_mut(|m| m.insert_temp(focus_id(d), true));
    }
    shown.push(shown_card.rect);
    let answer = if shown_card.cancel { Some(Answer::Cancel) } else { shown_card.row.and_then(|i| card.rows.get(i)).map(|r| r.answer) };
    if let Answer::Confirm(Some(choice)) = answer.unwrap_or(Answer::Cancel) {
        fields.insert("choice".into(), json!(choice));
    }
    if let Some(dm) = app.ui.dialog_mut(d.id) {
        dm.fields = fields;
    }
    if answer.is_some() {
        ctx.data_mut(|m| m.remove::<bool>(focus_id(d)));
    }
    Some(answer.map(|a| matches!(a, Answer::Confirm(_))))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn a_layer_mask_that_cannot_be_applied_offers_delete_first() {
        let f = json!({"__maskTrash": true, "kind": "pixel", "canApply": false}).as_object().cloned().unwrap_or_default();
        let c = super::card(&f).expect("the mask prompt is a card");
        assert!(matches!(c.rows.first().map(|r| r.answer), Some(super::Answer::Confirm(Some("delete")))));
    }

    #[test]
    fn a_filter_on_a_vector_layer_offers_the_smart_object_first() {
        let f = json!({"__rasterize": "shape", "filter": "filter.blur.gaussianBlur", "smartObject": true, "hrVector": "layer"});
        let c = super::card(&f.as_object().cloned().unwrap_or_default()).expect("the rasterize prompt is a card");
        assert!(matches!(c.rows.first().map(|r| r.answer), Some(super::Answer::Confirm(Some("smartObject")))));
    }

    #[test]
    fn deleting_a_swatch_folder_is_a_card() {
        let f = json!({"__hrSwatchDeleteFolder": true, "folder": "Client", "message": "Delete?"}).as_object().cloned().unwrap_or_default();
        assert!(super::card(&f).is_some());
    }

    #[test]
    fn other_dialogs_keep_their_window() {
        let f = json!({"__someOtherDialog": true}).as_object().cloned().unwrap_or_default();
        assert!(super::card(&f).is_none());
    }
}
