//! fork: the small yes/no questions drawn like the save prompt (UPSTREAM.md › Prompts as menu
//! cards): Delete Layer (Layers panel trash), a mask dropped on the trash, Delete Anchor Point on a
//! live shape, Save's "Replace?" questions (file changed on disk, name changed) and the
//! Rasterize question (painting or a filter on a type, vector, smart object or fill layer).
//!
//! They stay ordinary dialogs in the UI state (`ui.inspect`, `ui.dialog.set`, `ui.dialog.confirm`
//! and `ui.dialog.cancel` work as before, through each prompt's own `confirm`); only the window is
//! replaced by an `hr_menu_prompt` card in the middle of the window: a header with the question,
//! the answers as menu rows with their key, and "Don't show again" where the prompt had it.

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
    if super::delete_layer_prompt::owns(fields) {
        let delete =
            Row { icon: "trash", label: tl!("Delete"), hint: Hint::Enter, look: Look::Primary { danger: true }, key: None, answer: Answer::Confirm(None) };
        return Some(Card { title: None, icon: "trash", question: message(fields), detail: None, rows: vec![delete, cancel(tl!("Cancel"))], skip: true });
    }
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
    let mut answer: Option<Answer> = None;
    // Keys first, so a row's letter works before the pointer moves.
    if interactive {
        ctx.input_mut(|i| {
            for r in &card.rows {
                if let Some(k) = r.key
                    && i.consume_key(egui::Modifiers::NONE, k)
                {
                    answer = Some(r.answer);
                }
            }
        });
    }
    let focus_first = interactive && !ctx.data(|m| m.get_temp::<bool>(focus_id(d)).unwrap_or(false));
    let area = egui::Area::new(egui::Id::unique(("hr-card-prompt", d.id)))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .interactable(interactive);
    let shown_card = area.show(ctx, |ui| {
        menu::frame(&t).show(ui, |ui| {
            let w = WIDTH - 2.0 * menu::PAD;
            ui.set_width(w);
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            let title = card.title.map_or_else(|| super::display_title(d), str::to_string);
            menu::header(ui, w, None, Some(card.icon), &title, &card.question, &t);
            // A question too long for the header's one line shows in full under it.
            let long = card.question.chars().count() > 44;
            for text in long.then_some(card.question.as_str()).into_iter().chain(card.detail.as_deref()) {
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.add_sized(egui::vec2(w - 20.0, 0.0), egui::Label::new(egui::RichText::new(text).size(12.0).color(t.text_dim)).wrap());
                });
                ui.add_space(6.0);
            }
            let ids: Vec<egui::Id> = (0..card.rows.len()).map(|i| egui::Id::unique(("hr-card-prompt-row", d.id, i))).collect();
            let quiet = ui.memory(|m| m.focused()).is_some_and(|f| ids.iter().skip(1).any(|i| *i == f));
            for (i, r) in card.rows.iter().enumerate() {
                if r.answer == Answer::Cancel && card.skip {
                    menu::divider(ui, w, &t);
                    ui.horizontal(|ui| {
                        ui.set_min_height(28.0);
                        ui.add_space(10.0);
                        let mut skip = fields.get("skip").and_then(Value::as_bool).unwrap_or(false);
                        crate::widgets::checkbox(ui, &mut skip, tl!("Don't show again"));
                        fields.insert("skip".into(), json!(skip));
                    });
                } else if r.answer == Answer::Cancel {
                    menu::divider(ui, w, &t);
                }
                let resp = menu::row(ui, ids[i], w, r.icon, r.label, None, r.hint, r.look, quiet, &t);
                if i == 0 && focus_first {
                    resp.request_focus();
                }
                if resp.clicked() {
                    answer = Some(r.answer);
                }
            }
        })
    });
    if focus_first {
        ctx.data_mut(|m| m.insert_temp(focus_id(d), true));
    }
    shown.push(shown_card.response.rect);
    if interactive && answer.is_none() {
        ctx.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                answer = Some(Answer::Cancel);
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                answer = card.rows.first().map(|r| r.answer);
            }
        });
    }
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
    fn other_dialogs_keep_their_window() {
        let f = json!({"__someOtherDialog": true}).as_object().cloned().unwrap_or_default();
        assert!(super::card(&f).is_none());
    }
}
