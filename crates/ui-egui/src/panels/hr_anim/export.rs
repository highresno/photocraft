//! fork(animation): Animation mode's Export video (UPSTREAM.md › Animation mode): the header's menu of
//! formats, frames and size, and the export that runs on its own thread.

use egui::{Ui, vec2};
use serde_json::{Value, json};

use super::timeline::Snap;
use crate::PhotocraftApp;
use crate::theme::Tokens;

/// A video export on its own thread: frames done, frames in all, a stop request, the outcome.
#[derive(Clone, Default)]
pub(super) struct ExportJob(std::sync::Arc<ExportState>);

#[derive(Default)]
struct ExportState {
    done: std::sync::atomic::AtomicUsize,
    total: std::sync::atomic::AtomicUsize,
    cancel: std::sync::atomic::AtomicBool,
    result: std::sync::Mutex<Option<Result<Value, String>>>,
}

impl std::fmt::Debug for ExportJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ExportJob")
    }
}

impl PartialEq for ExportJob {
    fn eq(&self, o: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &o.0)
    }
}

impl ExportJob {
    fn progress(&self) -> (usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (self.0.done.load(Relaxed), self.0.total.load(Relaxed))
    }
    fn take_result(&self) -> Option<Result<Value, String>> {
        self.0.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take()
    }
}

/// Start exporting the active document's animation in the background, so the app stays usable.
fn start_export(app: &mut PhotocraftApp, params: Value) -> Result<(), String> {
    if app.ui.hr_anim.job.is_some() {
        return Err("An export is already running.".into());
    }
    let base = photocraft_engine::cmd::hr_export_cmds::snapshot(&app.session).map_err(|e| e.to_string())?;
    let job = ExportJob::default();
    let state = job.0.clone();
    std::thread::Builder::new()
        .name("video-export".into())
        .spawn(move || {
            use std::sync::atomic::Ordering::Relaxed;
            let r = photocraft_engine::cmd::hr_export_cmds::render(base, &params, &|done, total| {
                state.done.store(done, Relaxed);
                state.total.store(total, Relaxed);
                !state.cancel.load(Relaxed)
            });
            *state.result.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(r.map_err(|e| e.to_string()));
        })
        .map_err(|e| e.to_string())?;
    app.ui.hr_anim.job = Some(job);
    Ok(())
}

/// Report a finished background export in the status bar; keep repainting while one runs.
pub(super) fn poll_export(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(job) = app.ui.hr_anim.job.clone() else { return };
    match job.take_result() {
        Some(Ok(v)) => {
            app.ui.status = crate::i18n::fmt(crate::i18n::t("Exported {n} frames."), &[("n", &v["frames"].to_string())]);
            app.ui.status_error = false;
            app.ui.hr_anim.job = None;
        }
        Some(Err(e)) => {
            app.ui.status = e;
            app.ui.status_error = true;
            app.ui.hr_anim.job = None;
        }
        None => ctx.request_repaint_after(std::time::Duration::from_millis(150)),
    }
}

/// Formats offered by Export video: engine id, name, note, file extension.
const EXPORTS: [(&str, &str, &str, &str); 6] = [
    ("prores422hq", "QuickTime MOV, ProRes 422 HQ", "For editing in Premiere, Resolve, Final Cut. Large files.", "mov"),
    ("prores4444", "QuickTime MOV, ProRes 4444", "Keeps transparency. For overlays and motion graphics.", "mov"),
    ("h264", "MP4, H.264", "Small file for sharing and the web.", "mp4"),
    ("webm", "WebM, VP9", "For the web, can keep transparency.", "webm"),
    ("gif", "Animated GIF", "Short loops, 256 colours.", "gif"),
    ("png", "PNG sequence", "One image per frame, with transparency.", "png"),
];
const SCALES: [(f64, &str); 3] = [(1.0, "100%"), (2.0, "200%"), (0.5, "50%")];

pub(super) fn export_button(app: &mut PhotocraftApp, ui: &mut Ui, snap: &Snap) {
    let t = Tokens::get(ui.ctx());
    // While an export runs: its progress and a way to stop it, in place of the button.
    if let Some(job) = app.ui.hr_anim.job.clone() {
        let (done, total) = job.progress();
        let text = crate::i18n::fmt(crate::i18n::t("Exporting {done} / {total}"), &[("done", &done.to_string()), ("total", &total.to_string())]);
        ui.add(egui::ProgressBar::new(if total == 0 { 0.0 } else { done as f32 / total as f32 }).desired_width(140.0).text(text));
        if ui.add(egui::Button::new(egui::RichText::new(tl!("Cancel")).color(t.text_dim)).frame(false).min_size(vec2(0.0, 26.0))).clicked() {
            job.0.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        return;
    }
    let resp = ui.add(egui::Button::new(egui::RichText::new(tl!("Export video…")).color(t.text_dim)).frame(false).min_size(vec2(0.0, 26.0)));
    // File › Export › Render Video opens this same menu (see `open_export_menu`).
    if std::mem::take(&mut app.ui.hr_anim.open_export) {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
    }
    let mut go = None;
    egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(320.0);
        let (mut fi, mut all, mut si) = app.ui.hr_anim.export;
        ui.label(egui::RichText::new(tl!("Format")).color(t.text_dim));
        for (i, (_, name, note, _)) in EXPORTS.iter().enumerate() {
            let r = ui.radio(fi == i, egui::RichText::new(crate::i18n::t(name)).color(t.text)).on_hover_text(crate::i18n::t(note));
            if r.clicked() {
                fi = i;
            }
            ui.label(egui::RichText::new(crate::i18n::t(note)).size(11.0).color(t.text_faint));
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tl!("Frames")).color(t.text_dim));
            let mut pick = usize::from(all);
            if crate::widgets::dropdown(ui, "hr-anim-export-range", tl!("Frames"), &mut pick, &[(0, tl!("Start to End")), (1, tl!("Whole timeline"))], 140.0) {
                all = pick == 1;
            }
        });
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tl!("Size")).color(t.text_dim));
            let w = snap.size.0 as f64;
            let h = snap.size.1 as f64;
            let labels: Vec<String> = SCALES.iter().map(|(k, pct)| format!("{} × {} ({pct})", (w * k).round(), (h * k).round())).collect();
            let opts: Vec<(usize, &str)> = labels.iter().enumerate().map(|(i, l)| (i, l.as_str())).collect();
            crate::widgets::dropdown(ui, "hr-anim-export-size", tl!("Size"), &mut si, &opts, 180.0);
        });
        app.ui.hr_anim.export = (fi, all, si);
        ui.add_space(4.0);
        if crate::widgets::primary_button(ui, tl!("Export"), 120.0).clicked() {
            go = Some((fi, all, si));
            ui.close();
        }
    });
    if let Some((fi, all, si)) = go
        && let Err(e) = export_with(app, fi, all, si)
    {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Asks where to save and exports the video with format `fi`, all frames or Start to End, and
/// size `si` (the Export video menu's choices).
fn export_with(app: &mut PhotocraftApp, fi: usize, all: bool, si: usize) -> Result<Value, String> {
    let &(format, _, _, ext) = EXPORTS.get(fi).ok_or("unknown video format")?;
    let scale = SCALES.get(si).map_or(1.0, |s| s.0);
    let name = app.session.active().map_or_else(|| "Animation".to_string(), |st| st.doc.name.clone());
    let stem = std::path::Path::new(&name).file_stem().and_then(|s| s.to_str()).unwrap_or("Animation").to_string();
    app.pick_export(&format!("{stem}.{ext}"), move |app, path| {
        start_export(app, json!({"path": path, "format": format, "range": if all { "all" } else { "work" }, "scale": scale})).map(|()| Value::Null)
    })
}

/// fork(animation): Export Video from Search: the last choices of the Export video menu (UPSTREAM.md ›
/// Every feature in Search).
pub(crate) fn export_video(app: &mut PhotocraftApp) -> Result<Value, String> {
    if app.ui.hr_anim.job.is_some() {
        return Err("a video export is already running".into());
    }
    let (fi, all, si) = app.ui.hr_anim.export;
    export_with(app, fi, all, si)
}

/// fork(animation): File › Export › Render Video… opens the timeline's Export video menu, so there
/// is one video export (keys, drawings and masks per frame included). Animation mode opens first
/// when needed; automation with a `dir` still runs upstream's image-sequence render.
pub(crate) fn open_export_menu(app: &mut PhotocraftApp) -> Result<Value, String> {
    if app.session.active().is_none() {
        return Err("no document".into());
    }
    if app.ui.hr_anim.job.is_some() {
        return Err("a video export is already running".into());
    }
    super::set_mode(app, super::Mode::Animation);
    app.ui.hr_anim.open_export = true;
    Ok(Value::Null)
}
