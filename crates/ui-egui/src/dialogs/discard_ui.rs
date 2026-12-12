//! Save / Don't Save / Cancel prompt for actions that would throw away unsaved changes: closing
//! documents, Revert, and leaving the app (File › Exit or the window's close button).
//!
//! egui is immediate-mode, so the action is parked in [`Prompt`] while the modal is up and re-run
//! once every affected document has been answered. Cancel at any point drops it. Documents are
//! tracked by id, not tab index, so closing one elsewhere while the prompt is up can't retarget it.

use egui::Key;
use photocraft_doc::DocId;
use serde_json::{Value, json};

use crate::PhotocraftApp;

const EXIT: &str = "file.exit";

/// An action waiting on the user, and the dirty documents still to ask about.
pub struct Prompt {
    id: String,
    params: Value,
    /// The document the command was aimed at (`document` param, else the active one), if it has one.
    target: Option<DocId>,
    docs: Vec<DocId>,
    /// The document whose question has already put keyboard focus on its default answer.
    focused: Option<DocId>,
    /// fork(menus-prompts): how many documents the prompt asks about in all, for "2 of 3" (UPSTREAM.md › Save prompt as a menu).
    total: usize,
    /// The answer given to every document still to ask about, once "Apply to All" was used.
    auto: Option<Answer>,
    /// The document `auto` answered last: if it is asked about again, its save didn't go through.
    auto_answered: Option<DocId>,
    /// `auto` came from a control client (`saveAll`): its Saves are judged as automation.
    auto_control: bool,
    /// fork(menus-prompts): open at this point (a tab's × or middle click) instead of centred.
    at: Option<egui::Pos2>,
}

fn index_of(app: &PhotocraftApp, id: DocId) -> Option<usize> {
    app.session.documents().iter().position(|d| d.doc.id == id)
}

/// Which documents a command discards, relative to its target (the `document` param, else the active one).
#[derive(Clone, Copy)]
enum Reach {
    Target,
    AllButTarget,
    All,
}

/// Every command that can throw away unsaved changes. A new one only needs a row here.
const DISCARDING: &[(&str, Reach)] = &[
    ("file.close", Reach::Target),
    ("file.revert", Reach::Target),
    ("file.closeOthers", Reach::AllButTarget),
    ("file.closeAll", Reach::All),
    (EXIT, Reach::All),
];

fn reach(id: &str) -> Option<Reach> {
    DISCARDING.iter().find(|(c, _)| *c == id).map(|(_, r)| *r)
}

/// The command's target document and the unsaved documents it would discard (empty for commands
/// that discard nothing).
fn discarded(app: &PhotocraftApp, id: &str, params: &Value) -> (Option<DocId>, Vec<DocId>) {
    let docs = app.session.documents();
    let target = params.get("document").and_then(Value::as_u64).map(|i| i as usize).or(app.session.active_index());
    let affected: Vec<usize> = match reach(id) {
        Some(Reach::Target) => target.into_iter().collect(),
        Some(Reach::AllButTarget) => (0..docs.len()).filter(|&i| Some(i) != target).collect(),
        Some(Reach::All) => (0..docs.len()).collect(),
        None => Vec::new(),
    };
    let dirty = affected.into_iter().filter_map(|i| docs.get(i)).filter(|d| d.is_dirty()).map(|d| d.doc.id).collect();
    (target.and_then(|i| docs.get(i)).map(|d| d.doc.id), dirty)
}

/// Park `id` behind a prompt if it would discard unsaved work. Returns whether it did.
pub fn intercept(app: &mut PhotocraftApp, id: &str, params: &Value) -> bool {
    let at = app.discard_at.take(); // fork(menus-prompts): save prompt at the pointer
    let (target, docs) = discarded(app, id, params);
    if docs.is_empty() {
        return false;
    }
    // Once the window's GPU device is lost nothing can be drawn (`gpu_status::check_window`), so
    // the prompt would never show. While saving for recovery keeps failing, quitting (the close
    // button, File › Exit) must still go through rather than leave a blank window that can't be
    // closed.
    if id == EXIT && app.window_lost {
        log::warn!("quitting a window that lost its GPU device before its unsaved work could be saved for recovery");
        return false;
    }
    let total = docs.len();
    let prompt = Prompt {
        id: id.to_string(),
        params: params.clone(),
        target,
        docs,
        focused: None,
        total,
        auto: None,
        auto_answered: None,
        auto_control: false,
        at,
    };
    match &app.discard {
        None => ask(app, prompt),
        // Quitting overrides whatever is pending: it covers every document, so nothing is lost.
        Some(open) if id == EXIT && open.id != EXIT => ask(app, prompt),
        // Repeated quit requests (the X pressed again) keep the prompt, and the answers so far.
        Some(open) if open.id == id => {}
        Some(_) => {
            app.ui.status = tl!("Answer the unsaved-changes prompt first").into();
            app.ui.status_error = true;
        }
    }
    true
}

/// Puts up `prompt`. One over several documents shows the document it asks about first; each
/// later one is shown as it comes up (see [`advance`]).
fn ask(app: &mut PhotocraftApp, prompt: Prompt) {
    if !matches!(reach(&prompt.id), Some(Reach::Target)) {
        show_tab(app, prompt.docs.first().copied());
    }
    app.discard = Some(prompt);
}

/// Makes `doc` the active tab, if it is still open.
fn show_tab(app: &mut PhotocraftApp, doc: Option<DocId>) {
    if let Some(i) = doc.and_then(|d| index_of(app, d)) {
        app.session.set_active(i);
    }
}

impl PhotocraftApp {
    /// Whether closing now would lose work: a document has unsaved changes and closing wasn't
    /// confirmed. The web build has the browser ask before leaving the page while this holds (#1380).
    pub fn has_unsaved_work(&self) -> bool {
        !self.allow_close && self.session.documents().iter().any(|d| d.is_dirty())
    }
}

/// Called once per frame: holds back a window close request while there is unsaved work. Every
/// way of leaving (File › Exit / Quit, the close button, the OS's quit event, `app.quit`) ends up
/// here as a close request.
pub fn guard_window_close(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if !ctx.input(|i| i.viewport().close_requested()) {
        return;
    }
    if !app.allow_close && intercept(app, EXIT, &Value::Null) {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        return;
    }
    // A save or print worker must finish its external side effect before the process exits;
    // `jobs_ui` repeats the close after completion and keeps errors visible.
    if app.saving() || app.printing() {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        app.jobs.close_after_saves = true;
        return;
    }
    // Leaving: through the platform's own quit where there is one (see `Services::quit`), with
    // the window left open for it to close.
    if let Some(quit) = app.services.quit.as_mut() {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        quit();
    }
}

/// Moves on to the next document, or runs the parked action once none are left.
fn advance(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(p) = app.discard.as_mut() else { return };
    let answered = (!p.docs.is_empty()).then(|| p.docs.remove(0));
    let (next, one_by_one) = (p.docs.first().copied(), !matches!(reach(&p.id), Some(Reach::Target)));
    // Close All, Close Others and quitting close each document once it is answered, as Photoshop
    // does, and show the next one asked about: otherwise the tab just answered stays up and it
    // looks like it is being asked about again (#2547). Cancel then keeps only the unanswered ones.
    if one_by_one {
        if let Some(i) = answered.and_then(|d| index_of(app, d))
            && let Err(e) = crate::menus::invoke_unguarded(app, ctx, "file.close", json!({"document": i}))
        {
            app.ui.status = e;
            app.ui.status_error = true;
        }
        show_tab(app, next);
    }
    if next.is_some() {
        return;
    }
    // A save or close hook may have dirtied a document that was clean when the prompt opened (or
    // made a new one): ask about those before the final close, which discards without checking.
    if one_by_one && let Some(p) = app.discard.as_ref() {
        let (id, target) = (p.id.clone(), p.target);
        let rest: Vec<DocId> = app
            .session
            .documents()
            .iter()
            .filter(|d| d.is_dirty() && (matches!(reach(&id), Some(Reach::All)) || Some(d.doc.id) != target))
            .map(|d| d.doc.id)
            .collect();
        if !rest.is_empty() {
            show_tab(app, rest.first().copied());
            if let Some(p) = app.discard.as_mut() {
                (p.total, p.docs) = (rest.len(), rest);
                // Save All covered the documents asked about; these are asked about afresh.
                (p.auto, p.auto_answered, p.auto_control) = (None, None, false);
            }
            return;
        }
    }
    let Some(Prompt { id, mut params, target, .. }) = app.discard.take() else { return };
    if id == EXIT {
        app.allow_close = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        return;
    }
    if let Some(target) = target {
        // The tab may have moved since the command was issued; aim it at the same document.
        params = match index_of(app, target) {
            Some(i) => json!({"document": i}),
            // Close All may have closed its target above already; it still closes the rest.
            None if matches!(reach(&id), Some(Reach::All)) => json!({}),
            None => return,
        };
    }
    if let Err(e) = crate::menus::invoke_unguarded(app, ctx, &id, params) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Saves `doc`; true once it is saved. A document without a file to write back to asks where in
/// the save dialog: the prompt then hides until it is answered, and moves on only if it saved.
fn save(app: &mut PhotocraftApp, ctx: &egui::Context, doc: DocId) -> bool {
    let Some(i) = index_of(app, doc) else { return false };
    app.session.set_active(i);
    let saved = crate::menus::invoke_unguarded(app, ctx, "file.save", json!({}));
    if saved.is_ok() && app.file_dialog_open() {
        let ctx = ctx.clone();
        app.after_file_dialog(move |app, saved| {
            let saved = saved.map_err(couldnt_save)?;
            saved_document(app, &ctx, doc);
            Ok(saved)
        });
        return false;
    }
    match saved {
        // A Save Document script may have edited the document after it was written: still dirty.
        // A write the platform can't confirm (a web download) leaves it dirty too, and counts.
        Ok(_) => {
            !app.save_options_open()
                && !app.saving()
                && index_of(app, doc).is_some_and(|i| app.services.write_unconfirmed || !app.session.documents()[i].is_dirty())
        }
        // Backing out of the file dialog is the user's choice, not an error.
        Err(e) if e == crate::file_dialog::CANCELLED => false,
        Err(e) => {
            app.ui.status = couldnt_save(e);
            app.ui.status_error = true;
            false
        }
    }
}

/// A completed save may release the close prompt. Choosing a path only starts a layered TIFF
/// save; TIFF Options calls this after the write, and `jobs_ui` when a background save ends.
/// Copies and failed writes leave the doc dirty; so does any write when it is unconfirmed.
pub(crate) fn saved_document(app: &mut PhotocraftApp, ctx: &egui::Context, doc: DocId) {
    // Still the prompt that asked (quitting may have replaced it meanwhile).
    if !app.save_options_open()
        && app.discard.as_ref().and_then(|p| p.docs.first()) == Some(&doc)
        && index_of(app, doc).is_some_and(|i| app.services.write_unconfirmed || !app.session.documents()[i].is_dirty())
    {
        advance(app, ctx);
    }
}

/// A save failure as reported ("cancelled" stays as it is: it isn't reported).
fn couldnt_save(e: String) -> String {
    if e == crate::file_dialog::CANCELLED { e } else { format!("Couldn't save: {e}") }
}

/// Draws the unsaved-changes (or Revert) prompt while one is pending and acts on the button the
/// user picks; a refused or failed answer is reported in the status bar and the prompt stays.
pub fn show(app: &mut PhotocraftApp, ctx: &egui::Context) {
    // Save can ask for a path and then TIFF or Targa Options, and then write in the background.
    // Wait for all three; cancellation or a failed save brings us back.
    if app.file_dialog_open() || app.save_options_open() || app.saving() {
        // Hidden meanwhile: the question takes focus again when it comes back.
        if let Some(p) = app.discard.as_mut() {
            p.focused = None;
        }
        return;
    }
    let Some(p) = &app.discard else { return };
    let Some(&doc) = p.docs.first() else { return };
    let (exits, reverts) = (p.id == EXIT, p.id == "file.revert");
    let at = p.at; // fork(menus-prompts): save prompt at the pointer
    let (focus, offer_all) = (p.focused != Some(doc), p.docs.len() > 1 && !reverts);
    let Some(name) = index_of(app, doc).map(|i| app.session.documents()[i].doc.name.clone()) else {
        // Closed by something else while the prompt was up: nothing left to ask about.
        advance(app, ctx);
        return;
    };
    // "Apply to All" answers the rest one document per frame, as Photoshop does. A document that
    // comes back (its save was cancelled or failed) is asked about normally again, so a save that
    // can't succeed never repeats on its own.
    // An Apply to All a control client chose keeps judging each Save as that client's.
    match app.discard.as_ref().and_then(|p| p.auto.map(|a| (a, p.auto_answered == Some(doc), p.auto_control))) {
        Some((answer, false, from_control)) => {
            if let Some(p) = app.discard.as_mut() {
                p.auto_answered = Some(doc);
            }
            // A refused Save leaves this document first: the next frame asks about it normally.
            if let Err(e) = apply(app, ctx, doc, answer, from_control) {
                app.ui.status = e;
                app.ui.status_error = true;
            }
            ctx.request_repaint();
            return;
        }
        Some((_, true, _)) => {
            if let Some(p) = app.discard.as_mut() {
                p.auto = None;
                p.auto_control = false;
            }
        }
        None => {}
    }
    // Each question comes up with its default answer focused, as in Photoshop: the arrow keys then
    // move between the answers and Enter presses the focused one (#6441).
    if let Some(p) = app.discard.as_mut() {
        p.focused = Some(doc);
    }
    let mac = ctx.os() == egui::os::OperatingSystem::Mac;
    // fork(menus-prompts): drawn as a small menu with the keys on the right (UPSTREAM.md › Save prompt as a menu).
    let (remaining, total) = app.discard.as_ref().map_or((1, 1), |p| (p.docs.len(), p.total.max(p.docs.len())));
    let thumb = index_of(app, doc).and_then(|i| {
        let size = app.session.documents().get(i).map(|d| egui::vec2(d.doc.size.width as f32, d.doc.size.height as f32))?;
        crate::canvas::navigator_texture(app, ctx, i).map(|t| (t, size))
    });
    let subtitle = if reverts {
        tl!("Your changes will be lost").to_string()
    } else if total > 1 {
        crate::i18n::fmt(tl!("{n} of {total} unsaved"), &[("n", &(total - remaining + 1).to_string()), ("total", &total.to_string())])
    } else if exits {
        tl!("Unsaved changes, before quitting").to_string()
    } else {
        tl!("Unsaved changes").to_string()
    };
    let title = if reverts {
        crate::i18n::fmt(tl!("Revert “{name}”?"), &[("name", &name)])
    } else {
        crate::i18n::fmt(tl!("Save “{name}”?"), &[("name", &name)])
    };
    let view = hr_popover::View { title, subtitle, reverts, offer_all, remaining, focus, at, thumb };
    let mut pick = hr_popover::keys(ctx, &view, mac);
    let (clicked, close) = hr_popover::show(ctx, &view);
    pick = pick.or(clicked);
    if pick.is_none() && close {
        pick = Some(hr_popover::Pick::Cancel);
    }
    // Enter takes the default answer, unless the arrow keys or Tab focused a row: that one took
    // the Enter as a click.
    if pick.is_none() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
        pick = Some(if reverts { hr_popover::Pick::Discard } else { hr_popover::Pick::Save });
    }
    let Some(pick) = pick else { return };
    let answer = match pick {
        hr_popover::Pick::Save | hr_popover::Pick::SaveAll => Answer::Save,
        hr_popover::Pick::Discard => Answer::Discard,
        hr_popover::Pick::Cancel => Answer::Cancel,
    };
    if pick == hr_popover::Pick::SaveAll && offer_all {
        apply_to_rest(app, doc, answer, false);
    }
    if let Err(e) = apply(app, ctx, doc, answer, false) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Makes a Save or Don't Save answer about `doc` the answer for every document still to ask about.
/// `from_control` says a control client gave it, so each later Save is judged as automation too.
fn apply_to_rest(app: &mut PhotocraftApp, doc: DocId, answer: Answer, from_control: bool) {
    if !matches!(answer, Answer::Save | Answer::Discard) {
        return;
    }
    if let Some(p) = app.discard.as_mut() {
        p.auto = Some(answer);
        p.auto_answered = Some(doc);
        p.auto_control = from_control;
    }
}

/// Acts on the answer about `doc`, the document the prompt is asking about. `from_control` says
/// a control client gave it (`ui.dialog.confirm`). Save is refused when automation may not run
/// File › Save (see [`authorize_save`]); the prompt stays up.
fn apply(app: &mut PhotocraftApp, ctx: &egui::Context, doc: DocId, answer: Answer, from_control: bool) -> Result<(), String> {
    match answer {
        Answer::Cancel => app.discard = None,
        Answer::Discard => advance(app, ctx),
        Answer::Save => {
            authorize_save(app, from_control)?;
            if save(app, ctx, doc) {
                advance(app, ctx);
            }
        }
    }
    Ok(())
}

/// Save writes the document back over its own file, as File › Save does, so automation (a
/// control client's answer, a control request's gate or synthetic input) is judged for
/// `file.save` before it runs: a client allowed to close a document can't use the prompt to
/// write a file its policy keeps it from. A control answer counts as automation even when its
/// services install no session gate (only the command callback). The installed gate (or the
/// services' policy) and the command callback both judge it, and with neither available the
/// Save is refused rather than run unjudged.
fn authorize_save(app: &PhotocraftApp, from_control: bool) -> Result<(), String> {
    if !(from_control || app.automation_input || app.session.authorize.is_some()) {
        return Ok(());
    }
    let params = json!({});
    let gate = app.session.authorize.or(app.services.automation_authorize);
    if let Some(gate) = gate {
        gate("file.save", &params).map_err(|e| e.to_string())?;
    }
    match app.services.automation_command.as_ref() {
        Some(authorize) => authorize("file.save", &params),
        None if gate.is_some() => Ok(()),
        None => Err("automation command `file.save` is refused: no automation policy is available to judge it".into()),
    }
}

/// The id `ui.inspect` lists the prompt under; `ui.dialog.confirm` and `ui.dialog.cancel` answer
/// it by this id, so a control client can see and answer it like the window's buttons (#4920).
pub const CONTROL_ID: &str = "discard";

/// The prompt as `ui.inspect` lists it among the dialogs: the command waiting on it, the document
/// it asks about, how many are still to answer, and the choices `ui.dialog.confirm` takes.
pub fn inspect(app: &PhotocraftApp) -> Option<Value> {
    let p = app.discard.as_ref()?;
    let doc = *p.docs.first()?;
    let name = index_of(app, doc).and_then(|i| app.session.documents().get(i)).map(|d| d.doc.name.clone())?;
    let reverts = p.id == "file.revert";
    let choices = choices(reverts, p.docs.len() > 1);
    let default = if reverts { "dontSave" } else { "save" };
    Some(json!({
        "id": CONTROL_ID,
        "kind": "unsavedChanges",
        "title": if reverts { "Revert" } else { "Unsaved changes" },
        "fields": {"command": p.id, "document": name, "remaining": p.docs.len(), "choices": choices, "default": default},
    }))
}

/// The command the prompt holds back and its params, for the automation policy to see before a
/// control client answers it.
pub fn pending_command(app: &PhotocraftApp) -> Option<(String, Value)> {
    app.discard.as_ref().map(|p| (p.id.clone(), p.params.clone()))
}

/// The answers a control client can give: `save`, `dontSave` and `cancel`, plus `saveAll` and
/// `dontSaveAll` (the "Apply to All" box) while more than one document is left to ask about.
/// Revert takes `dontSave` or `cancel` only.
fn choices(reverts: bool, several: bool) -> Vec<&'static str> {
    match (reverts, several) {
        (true, _) => vec!["dontSave", "cancel"],
        (false, false) => vec!["save", "dontSave", "cancel"],
        (false, true) => vec!["save", "saveAll", "dontSave", "dontSaveAll", "cancel"],
    }
}

/// Answers the prompt for a control client: `save`, `dontSave` or `cancel` (Revert takes
/// `dontSave` or `cancel`); `saveAll` and `dontSaveAll` answer for every document still to ask
/// about. Like the buttons, Save may first ask for a path in the save dialog. Save is always
/// judged as automation for `file.save`, whatever gate the request installed.
pub fn answer_control(app: &mut PhotocraftApp, ctx: &egui::Context, choice: &str) -> Result<Value, String> {
    answer_choice(app, ctx, choice, true)
}

/// Answers the prompt with `choice` (see [`answer_control`]); `from_control` says a control
/// client chose it, so its Save is judged as automation even without a session gate.
pub(crate) fn answer_choice(app: &mut PhotocraftApp, ctx: &egui::Context, choice: &str, from_control: bool) -> Result<Value, String> {
    let Some(doc) = app.discard.as_ref().and_then(|p| p.docs.first().copied()) else {
        return Err("no unsaved-changes prompt is open".into());
    };
    if app.file_dialog_open() || app.save_options_open() || app.saving() {
        return Err("the unsaved-changes prompt is waiting for a save to finish".into());
    }
    let reverts = app.discard.as_ref().is_some_and(|p| p.id == "file.revert");
    let several = app.discard.as_ref().is_some_and(|p| p.docs.len() > 1);
    let (answer, all) = match choice {
        "save" if !reverts => (Answer::Save, false),
        "saveAll" if !reverts && several => (Answer::Save, true),
        "dontSave" => (Answer::Discard, false),
        "dontSaveAll" if !reverts && several => (Answer::Discard, true),
        "cancel" => (Answer::Cancel, false),
        other => {
            let choices = choices(reverts, several);
            let (last, rest) = choices.split_last().unwrap_or((&"cancel", &[]));
            return Err(format!("unknown choice `{other}`: {} or {last}", rest.join(", ")));
        }
    };
    // The client's answer replaces one Apply to All left behind (a save that failed at once).
    if let Some(p) = app.discard.as_mut() {
        (p.auto, p.auto_answered, p.auto_control) = (None, None, false);
    }
    if all {
        apply_to_rest(app, doc, answer, from_control);
    }
    apply(app, ctx, doc, answer, from_control)?;
    Ok(json!({"open": app.discard.is_some(), "fileDialog": app.file_dialog_open()}))
}

#[derive(Clone, Copy)]
enum Answer {
    Save,
    Discard,
    Cancel,
}

mod hr_popover; // fork(menus-prompts): UPSTREAM.md › Save prompt as a menu

#[cfg(test)]
mod tests;
