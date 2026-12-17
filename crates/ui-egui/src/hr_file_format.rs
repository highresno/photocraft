//! fork(smart-objects-io): Imagine's own `.imagine` files and the build stamp in them (Magnus
//! 2026-12-17; UPSTREAM.md › Imagine files (.imagine) with build stamp).
//!
//! - Save on an old `.pcraft` writes `name.imagine` beside it; once that is written, the old file
//!   goes to the Recycle Bin and a toast says so. When `name.imagine` already exists, Save As asks.
//! - Opening a file saved by a newer Imagine build shows a toast (it may look different here).
//! - File Info shows which builds created and last saved the document.
//!
//! The stamp itself is written by `photocraft-format` (`HrBuilds::stamped`) on every native save.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant};

use photocraft_doc::DocId;
use photocraft_doc::hr_builds::{self, BuildStamp, HrBuilds};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;

/// How long a toast stays without the pointer on it.
const SHOWN_FOR: Duration = Duration::from_secs(6);

#[derive(Default)]
struct Local {
    /// Old `.pcraft` files waiting for their `.imagine` save to finish: (new path, old path).
    pending: Vec<(String, String)>,
    /// Documents saved to a native file in this run: their file now carries this build's stamp.
    saved: HashSet<DocId>,
    /// Documents already checked for a newer build's stamp.
    checked: HashSet<DocId>,
    toast: Option<(String, String, Instant)>,
}

thread_local! {
    static LOCAL: RefCell<Local> = RefCell::new(Local::default());
}

fn is_ext(path: &str, ext: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn toast(title: String, text: String) {
    LOCAL.with(|l| l.borrow_mut().toast = Some((title, text, Instant::now())));
}

/// File › Save on a document whose own file is an old `.pcraft`: saves `name.imagine` instead (or
/// asks with Save As when that file exists). `None` for any other document.
pub(crate) fn save_legacy(app: &mut PhotocraftApp, choices: crate::FormatChoices) -> Option<Result<Value, String>> {
    let own = app.session.active()?.path.clone()?;
    if !is_ext(&own, photocraft_format::LEGACY_EXTENSION) {
        return None;
    }
    let new = Path::new(&own).with_extension(photocraft_format::EXTENSION).to_string_lossy().into_owned();
    if Path::new(&new).exists() {
        // Never write over another file unasked: Save As suggests the .imagine name and the
        // system dialog confirms the replace.
        return Some(app.save_as_with(None, choices));
    }
    LOCAL.with(|l| l.borrow_mut().pending.push((new.clone(), own)));
    let r = app.save_as_with(Some(new.clone()), choices);
    if r.is_err() {
        LOCAL.with(|l| l.borrow_mut().pending.retain(|(n, _)| *n != new));
    }
    Some(r)
}

/// A save of `doc` to `path` (not a copy) was written.
pub(crate) fn saved(app: &mut PhotocraftApp, doc: DocId, path: &str) {
    if !Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(photocraft_format::is_native_extension) {
        return;
    }
    let old = LOCAL.with(|l| {
        let mut l = l.borrow_mut();
        l.saved.insert(doc);
        let at = l.pending.iter().position(|(n, _)| n == path)?;
        Some(l.pending.remove(at).1)
    });
    let Some(old) = old else { return };
    app.remove_recent(&old);
    let name = crate::file_open::display_name(path);
    let title = crate::i18n::fmt(tl!("Saved as {name}"), &[("name", name.as_str())]);
    if cfg!(windows) {
        let worker = old.clone();
        if let Err(e) = std::thread::Builder::new().name("hr-recycle".into()).spawn(move || recycle(&worker)) {
            log::warn!("Recycle {old}: {e}");
        }
        toast(title, tl!("The old .pcraft file is in the Recycle Bin.").to_string());
    } else {
        toast(title, tl!("The old .pcraft file is still there.").to_string());
    }
}

/// Moves `path` (a file or a folder bundle) to the Recycle Bin through PowerShell: the UI crate
/// has no Win32 bindings. The path goes in an environment variable, so no quoting is needed.
fn recycle(path: &str) {
    let script = "Add-Type -AssemblyName Microsoft.VisualBasic; $p = $env:HR_RECYCLE_PATH; \
        if (Test-Path -LiteralPath $p -PathType Container) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($p, 'OnlyErrorDialogs', 'SendToRecycleBin') } \
        elseif (Test-Path -LiteralPath $p) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, 'OnlyErrorDialogs', 'SendToRecycleBin') }";
    let mut c = std::process::Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).env("HR_RECYCLE_PATH", path).stdin(std::process::Stdio::null());
    crate::hr_update::engine::hide_window(&mut c);
    match c.output() {
        Ok(o) if o.status.success() => {}
        Ok(o) => log::warn!("Recycle {path}: {}", String::from_utf8_lossy(&o.stderr).trim()),
        Err(e) => log::warn!("Recycle {path}: {e}"),
    }
}

/// The builds File Info shows for the active document: what its file says, with this build as
/// the last saver once it was saved here.
fn builds(app: &PhotocraftApp) -> Option<HrBuilds> {
    let st = app.session.active()?;
    let mut b = st.doc.metadata.hr_builds.clone();
    if LOCAL.with(|l| l.borrow().saved.contains(&st.doc.id)) {
        b = b.stamped();
    }
    Some(b)
}

/// File Info's `__imagine` rows: [label, value] pairs.
pub(crate) fn file_info_rows(app: &PhotocraftApp) -> Value {
    let b = builds(app).unwrap_or_default();
    let show = |s: &Option<BuildStamp>| s.as_ref().map_or_else(|| tl!("Unknown (saved before build stamps)").to_string(), BuildStamp::display);
    let mut rows = vec![json!([tl!("Created with"), show(&b.created)]), json!([tl!("Last saved with"), show(&b.saved)])];
    if let Some(now) = hr_builds::current() {
        rows.push(json!([tl!("This build"), now.display()]));
    }
    Value::Array(rows)
}

/// File Info's read-only Imagine section, under Camera Data.
pub(crate) fn file_info_section(ui: &mut egui::Ui, f: &serde_json::Map<String, Value>) {
    let Some(rows) = f.get("__imagine").and_then(Value::as_array).filter(|r| !r.is_empty()) else { return };
    ui.add_space(10.0);
    ui.label(egui::RichText::new(tl!("Imagine Build")).font(crate::theme::semibold(13.0)));
    ui.add_space(4.0);
    egui::Grid::new("form-imagine-build").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
        for row in rows {
            let (Some(label), Some(value)) = (row.get(0).and_then(Value::as_str), row.get(1).and_then(Value::as_str)) else { continue };
            ui.label(label);
            ui.add(egui::Label::new(value).selectable(true));
            ui.end_row();
        }
    });
}

/// Once per frame: checks each newly opened document's stamp, and draws the toast.
pub(crate) fn tick(app: &mut PhotocraftApp, ctx: &egui::Context) {
    if let (Some(st), Some(now)) = (app.session.active(), hr_builds::current()) {
        let id = st.doc.id;
        let first = LOCAL.with(|l| l.borrow_mut().checked.insert(id));
        if first && let Some(saved) = st.doc.metadata.hr_builds.saved.as_ref().filter(|s| s.newer_than(now)) {
            let title = tl!("Saved by a newer Imagine build").to_string();
            let text = crate::i18n::fmt(
                tl!("{name} was saved by the build from {date}. Some things may look different here."),
                &[("name", st.doc.name.as_str()), ("date", saved.date.as_str())],
            );
            toast(title, text);
        }
    }
    show(ctx);
}

fn show(ctx: &egui::Context) {
    let Some((title, text, since)) = LOCAL.with(|l| l.borrow().toast.clone()) else { return };
    if since.elapsed() > SHOWN_FOR {
        LOCAL.with(|l| l.borrow_mut().toast = None);
        return;
    }
    let t = Tokens::get(ctx);
    let mut close = false;
    let card = crate::widgets::hr_toast::show(ctx, egui::Id::unique("hr-file-toast"), &t, &title, &text, |ui| {
        if crate::widgets::hr_toast::button(ui, &t, "OK") {
            close = true;
        }
    });
    if close {
        LOCAL.with(|l| l.borrow_mut().toast = None);
    } else if card.contains_pointer() {
        LOCAL.with(|l| {
            if let Some((_, _, since)) = l.borrow_mut().toast.as_mut() {
                *since = Instant::now();
            }
        });
        ctx.request_repaint_after(SHOWN_FOR);
    } else {
        ctx.request_repaint_after(SHOWN_FOR.saturating_sub(since.elapsed()));
    }
}
