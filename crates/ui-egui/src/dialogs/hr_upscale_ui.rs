//! fork(ai-upscale): Image › AI Upscale (docs/fork/ai-upscale.md): the scale, the model (Faithful or
//! Creative, with its creativity), and a look at a part of the image before and after.
//!
//! An ordinary command dialog: `ui.dialog.set` changes `scale` (2 or 4), `mode` and `creativity`,
//! `ui.dialog.confirm` starts `image.aiUpscale`. A model that isn't on this computer yet is
//! downloaded from here.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use egui::{ColorImage, Rect, Sense, TextureHandle, TextureOptions, Ui, pos2, vec2};
use photocraft_doc::DocId;
use photocraft_engine::cmd::hr_upscale_cmds as engine;
use photocraft_ml::{GenSetup, Upscaler};
use serde_json::{Map, Value, json};

use crate::PhotocraftApp;
use crate::theme::Tokens;

pub const COMMAND: &str = "image.aiUpscale";
const MARK: &str = "__hrAiUpscale";
/// Side of each of the two pictures.
const PANE: f32 = 280.0;
const GAP: f32 = 12.0;
pub const WIDTH: f32 = 2.0 * PANE + GAP;
/// How long the choices stay the same before the model runs for the preview.
const SETTLE: Duration = Duration::from_millis(300);
/// A preview whose dialog wasn't drawn for this long is called off.
const GONE: Duration = Duration::from_secs(2);

pub fn owns(fields: &Map<String, Value>) -> bool {
    fields.contains_key(MARK)
}

pub fn open(app: &mut PhotocraftApp) -> u64 {
    let saved = app.session.prefs().dialogs.get(COMMAND).and_then(Value::as_object).cloned().unwrap_or_default();
    let get = |k: &str, d: Value| saved.get(k).cloned().unwrap_or(d);
    let fields = json!({
        MARK: true,
        "__command": COMMAND,
        "__label": tl!("AI Upscale"),
        "scale": get("scale", json!(2)),
        "mode": get("mode", json!("faithful")),
        "creativity": get("creativity", json!(engine::CREATIVITY)),
    });
    app.ui.open_dialog(crate::state::DialogKind::Command, fields.as_object().cloned().unwrap_or_default())
}

fn choice(f: &Map<String, Value>) -> (usize, Upscaler) {
    let scale = if f.get("scale").and_then(Value::as_u64) == Some(4) { 4 } else { 2 };
    let creativity =
        f.get("creativity").and_then(Value::as_f64).map_or(engine::CREATIVITY, |v| v.round().clamp(0.0, f64::from(photocraft_ml::MAX_CREATIVITY)) as u32);
    let creative = f.get("mode").and_then(Value::as_str) == Some("creative");
    (scale, if creative { Upscaler::Creative { creativity } } else { Upscaler::Faithful })
}

/// OK waits for the model.
pub fn can_confirm(f: &Map<String, Value>) -> bool {
    !owns(f) || photocraft_ml::upscaler_setup(choice(f).1) == GenSetup::Ready
}

pub fn confirm(app: &mut PhotocraftApp, f: &Map<String, Value>) -> Result<Value, String> {
    WANTED.fetch_add(1, Ordering::SeqCst); // the graphics card is for the job now
    let (scale, model) = choice(f);
    let params = match model {
        Upscaler::Faithful => json!({"scale": scale, "mode": "faithful"}),
        Upscaler::Creative { creativity } => json!({"scale": scale, "mode": "creative", "creativity": creativity}),
    };
    let r = app.run(COMMAND, params)?;
    let keep: Map<String, Value> = ["scale", "mode", "creativity"].iter().filter_map(|k| Some(((*k).to_string(), f.get(*k)?.clone()))).collect();
    app.session.prefs.edit(|prefs| prefs.dialogs.insert(COMMAND.into(), Value::Object(keep)));
    Ok(r)
}

pub fn body(app: &mut PhotocraftApp, ui: &mut Ui, f: &mut Map<String, Value>) {
    ui.set_width(WIDTH);
    let (mut scale, model) = choice(f);
    panes(app, ui, f, scale, model);
    ui.add_space(GAP);

    let labels = [tl!("Scale"), tl!("Style"), tl!("Creativity"), tl!("New Size")];
    let col = crate::widgets::label_column_width(ui, &labels, 0.0, PANE);
    let row = |ui: &mut Ui, label: &str, add: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal(|ui| {
            crate::widgets::form_label(ui, label, col);
            add(ui);
        });
    };
    row(ui, tl!("Scale"), &mut |ui| {
        if crate::widgets::hr_segmented::segmented(ui, "hr-upscale-scale", tl!("Scale"), &mut scale, &[(2, "2x"), (4, "4x")], None) {
            f.insert("scale".into(), json!(scale));
        }
    });
    let mut creative = matches!(model, Upscaler::Creative { .. });
    row(ui, tl!("Style"), &mut |ui| {
        let options = [(false, tl!("Faithful")), (true, tl!("Creative"))];
        if crate::widgets::hr_segmented::segmented(ui, "hr-upscale-style", tl!("Style"), &mut creative, &options, None) {
            f.insert("mode".into(), json!(if creative { "creative" } else { "faithful" }));
        }
    });
    if let Upscaler::Creative { creativity } = model {
        let mut v = creativity as f32;
        if crate::widgets::form_slider_line(ui, tl!("Creativity"), col, &mut v, 0.0..=photocraft_ml::MAX_CREATIVITY as f32, "").changed() {
            f.insert("creativity".into(), json!(v.round() as u32));
        }
    }
    if let Some((w, h)) = size(app) {
        let t = Tokens::get(ui.ctx());
        row(ui, tl!("New Size"), &mut |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(egui::RichText::new(format!("{} × {} px", w as usize * scale, h as usize * scale)).color(t.text));
            });
        });
    }
}

/// The size the user knows: the active artboard's, else the document's.
fn size(app: &PhotocraftApp) -> Option<(u32, u32)> {
    use photocraft_engine::artboard_cmds::hr_model;
    match hr_model::active_board(&app.session) {
        Some((_, r)) if hr_model::enabled() => Some((r.width(), r.height())),
        _ => app.session.active().map(|d| (d.doc.size.width, d.doc.size.height)),
    }
}

// ---------------------------------------------------------------------------------------------
// Before and after
// ---------------------------------------------------------------------------------------------

/// What a preview shows.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    doc: DocId,
    revision: u64,
    centre: (i32, i32),
    scale: usize,
    model: Upscaler,
}

/// Counts up whenever the running preview is no longer wanted.
static WANTED: AtomicU64 = AtomicU64::new(0);

type Answer = Arc<Mutex<Option<Result<ColorImage, String>>>>;

/// The two pictures, kept while the dialog is open.
#[derive(Clone)]
struct Look {
    key: Key,
    since: Instant,
    before: TextureHandle,
    after: Option<(Key, Result<TextureHandle, String>)>,
    running: Option<(Key, Answer)>,
    drawn: Arc<Mutex<Instant>>,
}

fn image(px: &[[f32; 3]], w: usize, h: usize) -> ColorImage {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let mut out = ColorImage::filled([w, h], egui::Color32::BLACK);
    for (o, p) in out.pixels.iter_mut().zip(px) {
        *o = egui::Color32::from_rgb(byte(p[0]), byte(p[1]), byte(p[2]));
    }
    out
}

fn panes(app: &mut PhotocraftApp, ui: &mut Ui, f: &mut Map<String, Value>, scale: usize, model: Upscaler) {
    let t = Tokens::get(ui.ctx());
    let (area, r) = ui.allocate_exact_size(vec2(WIDTH, PANE), Sense::click_and_drag());
    let left = Rect::from_min_size(area.min, vec2(PANE, PANE));
    let right = Rect::from_min_size(pos2(area.right() - PANE, area.top()), vec2(PANE, PANE));
    for p in [left, right] {
        ui.painter().rect_filled(p, 0.0, t.field);
    }
    let Some(st) = app.session.active() else { return };
    let (doc, revision) = (st.doc.clone(), st.revision);
    // Dragging moves the part shown.
    let num = |k: &str| f.get(k).and_then(Value::as_f64);
    let mut at = (num("__x").unwrap_or(f64::from(doc.size.width) / 2.0), num("__y").unwrap_or(f64::from(doc.size.height) / 2.0));
    if num("__x").is_none()
        && let Some((_, b)) = photocraft_engine::artboard_cmds::hr_model::active_board(&app.session)
    {
        at = (f64::from(b.x0) + f64::from(b.width()) / 2.0, f64::from(b.y0) + f64::from(b.height()) / 2.0);
    }
    if r.dragged() {
        let k = f64::from(engine::PREVIEW) / f64::from(PANE);
        at = (at.0 - f64::from(r.drag_delta().x) * k, at.1 - f64::from(r.drag_delta().y) * k);
    }
    let half = |n: u32| f64::from(engine::PREVIEW.min(n)) / 2.0;
    let within = |v: f64, n: u32| v.clamp(half(n), (f64::from(n) - half(n)).max(half(n)));
    at = (within(at.0, doc.size.width), within(at.1, doc.size.height));
    f.insert("__x".into(), json!(at.0));
    f.insert("__y".into(), json!(at.1));
    if r.hovered() || r.dragged() {
        ui.ctx().set_cursor_icon(if r.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
    }

    let key = Key { doc: doc.id, revision, centre: (at.0.round() as i32, at.1.round() as i32), scale, model };
    let slot = egui::Id::unique("hr-upscale-look");
    let ctx = ui.ctx().clone();
    let part = engine::preview_rect(&doc, key.centre, engine::PREVIEW);
    let old = ctx.data(|d| d.get_temp::<Look>(slot));
    let same_part = |a: &Key| (a.doc, a.revision, a.centre) == (key.doc, key.revision, key.centre);
    let mut look = match old {
        Some(l) if l.key == key => l,
        old => {
            let before = match &old {
                Some(l) if same_part(&l.key) => l.before.clone(),
                _ => ctx.load_texture(
                    "hr-upscale-before",
                    image(&engine::pictures_at(&doc, part), part.width() as usize, part.height() as usize),
                    TextureOptions::NEAREST,
                ),
            };
            let (after, running, drawn) = old.map_or_else(|| (None, None, Arc::new(Mutex::new(Instant::now()))), |l| (l.after, l.running, l.drawn));
            Look { key, since: Instant::now(), before, after, running, drawn }
        }
    };
    *look.drawn.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    follow(&ctx, &mut look, &doc, (part.width() as usize, part.height() as usize));

    let fit = |pane: Rect| {
        let k = PANE / engine::PREVIEW as f32;
        Rect::from_center_size(pane.center(), vec2(part.width() as f32 * k, part.height() as f32 * k))
    };
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let painter = ui.painter().clone();
    let draw = |tex: &TextureHandle, pane: Rect, tint| painter.image(tex.id(), fit(pane), whole, tint);
    draw(&look.before, left, egui::Color32::WHITE);
    // What lies over the pictures leaves the layout below them alone.
    let mut over = ui.new_child(egui::UiBuilder::new().max_rect(area));
    match &look.after {
        Some((k, Ok(tex))) if *k == key => {
            draw(tex, right, egui::Color32::WHITE);
        }
        Some((k, Err(why))) if *k == key => {
            let red = over.visuals().error_fg_color;
            over.put(right.shrink(GAP), egui::Label::new(egui::RichText::new(why).color(red)).wrap());
        }
        _ => {
            draw(&look.before, right, egui::Color32::from_white_alpha(90));
            if photocraft_ml::upscaler_setup(model) == GenSetup::Ready {
                over.put(Rect::from_center_size(right.center(), vec2(24.0, 24.0)), egui::Spinner::new());
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(slot, look));
    over.scope_builder(egui::UiBuilder::new().max_rect(right.shrink(GAP)).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)), |ui| {
        download(app, ui, model);
    });
}

/// Takes the running preview's answer and starts the next one once the choices have settled.
fn follow(ctx: &egui::Context, look: &mut Look, doc: &Arc<photocraft_doc::Document>, (w, h): (usize, usize)) {
    let done = look.running.as_ref().and_then(|(key, answer)| Some((*key, answer.lock().unwrap_or_else(PoisonError::into_inner).take()?)));
    if let Some((key, done)) = done {
        look.after = Some((key, done.map(|img| ctx.load_texture("hr-upscale-after", img, TextureOptions::LINEAR))));
        look.running = None;
    }
    if look.after.as_ref().is_some_and(|(k, _)| *k == look.key) || photocraft_ml::upscaler_setup(look.key.model) != GenSetup::Ready {
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(100));
    if look.since.elapsed() < SETTLE {
        return;
    }
    if let Some((key, _)) = &look.running {
        if *key != look.key {
            WANTED.fetch_add(1, Ordering::SeqCst);
        }
        return;
    }
    let (key, doc, drawn, mine) = (look.key, doc.clone(), look.drawn.clone(), WANTED.load(Ordering::SeqCst));
    let answer = Answer::default();
    let to = answer.clone();
    let work = move || {
        let cancel = || WANTED.load(Ordering::SeqCst) != mine || drawn.lock().unwrap_or_else(PoisonError::into_inner).elapsed() > GONE;
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine::preview(&doc, key.centre, key.model, key.scale, &cancel)))
            .unwrap_or_else(|_| Err(photocraft_engine::EngineError::Other("the preview failed".into())));
        let made = made.map(|px| image(&px, w * key.scale, h * key.scale)).map_err(|e| e.to_string());
        *to.lock().unwrap_or_else(PoisonError::into_inner) = Some(made);
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(e) = std::thread::Builder::new().name("upscale-preview".into()).spawn(work) {
        look.after = Some((key, Err(e.to_string())));
        return;
    }
    #[cfg(target_arch = "wasm32")]
    work();
    look.running = Some((key, answer));
}

/// The model's one-time download, while it isn't here.
fn download(app: &mut PhotocraftApp, ui: &mut Ui, model: Upscaler) {
    let mode = if model == Upscaler::Faithful { "faithful" } else { "creative" };
    let about = if model == Upscaler::Faithful {
        tl!("VOSR 2.0 (Apache License 2.0) runs on this PC. It is downloaded once.")
    } else {
        tl!("Kandinsky ImageSR 2.0 (MIT License) runs on this PC with stable-diffusion.cpp. It is downloaded once.")
    };
    if crate::hr_genfill_ui::model_download(ui, photocraft_ml::upscaler_setup(model), about) {
        let r = app.run("image.aiUpscaleSetup", json!({"mode": mode, "download": true}));
        crate::hr_genfill_ui::report(app, r);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;

    fn harness(app: PhotocraftApp) -> Harness<'static, PhotocraftApp> {
        Harness::builder()
            .with_size(vec2(900.0, 700.0))
            .with_step_dt(1.0 / 30.0)
            .with_context_setup(|ctx| PhotocraftApp::setup_context(ctx, crate::theme::FIXED_THEME.unwrap_or(crate::theme::ThemeKind::ProMedium)))
            .build_ui_state(|ui, app| crate::dialogs::show(app, ui.ctx()), app)
    }

    fn app() -> PhotocraftApp {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), Default::default());
        app.run("file.new", json!({"width": 300, "height": 200})).unwrap();
        app
    }

    #[test]
    fn the_menu_opens_the_dialog_and_ok_waits_for_the_model() {
        let mut app = app();
        crate::menus::invoke(&mut app, &egui::Context::default(), COMMAND, json!({})).unwrap();
        assert!(owns(&app.ui.dialogs.first().unwrap().fields));
        let mut h = harness(app);
        h.run_steps(4);
        assert!(h.query_by_label("600 × 400 px").is_some());
        let (close, cancel) = (h.get_by_label("Close").rect(), h.get_by_label("Cancel").rect());
        assert!(cancel.top() > close.bottom() + PANE, "the choices are below the pictures");
        assert!(h.query_by_label("Creativity").is_none());
        h.get_by_label("Creative").click();
        h.get_by_label("4x").click();
        h.run_steps(4);
        assert!(h.query_by_label("1200 × 800 px").is_some());
        let f = h.state().ui.dialogs.first().unwrap().fields.clone();
        assert_eq!(choice(&f), (4, Upscaler::Creative { creativity: engine::CREATIVITY }));
        // No model on a test computer.
        assert!(!can_confirm(&f));
        assert!(can_confirm(&Map::new()), "other dialogs");
    }

    #[test]
    fn the_part_shown_stays_inside_the_image() {
        let mut app = app();
        let id = open(&mut app);
        app.ui.dialog_mut(id).unwrap().fields.insert("__x".into(), json!(-5000.0));
        app.ui.dialog_mut(id).unwrap().fields.insert("__y".into(), json!(1e12));
        let mut h = harness(app);
        h.run_steps(3);
        let f = &h.state().ui.dialogs.first().unwrap().fields;
        assert_eq!((f["__x"].as_f64(), f["__y"].as_f64()), (Some(64.0), Some(136.0)));
    }

    /// For a look at the dialog: `UPSCALE_IN=photo.png UPSCALE_SHOT=out.png`, with the models in
    /// `PHOTOCRAFT_MODELS_DIR` (without them it shows the download button).
    #[test]
    #[ignore = "writes a picture to look at"]
    fn picture_of_the_dialog() {
        photocraft_ml::enable();
        let services = crate::Services {
            import: Some(Box::new(|name: &str, bytes: &[u8], opts: &photocraft_io::ImportOptions| {
                photocraft_io::import_with_options(name, bytes, opts).map(|r| (r.document, r.warnings)).map_err(|e| e.to_string())
            })),
            ..Default::default()
        };
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), services);
        app.open_path(&std::env::var("UPSCALE_IN").unwrap()).unwrap();
        let id = open(&mut app);
        if let Ok(mode) = std::env::var("UPSCALE_MODE") {
            app.ui.dialog_mut(id).unwrap().fields.insert("mode".into(), json!(mode));
        }
        let mut h = harness(app);
        for _ in 0..std::env::var("UPSCALE_WAIT").map_or(1, |s| s.parse::<usize>().unwrap() * 5) {
            h.run_steps(1);
            std::thread::sleep(Duration::from_millis(200));
        }
        h.render().unwrap().save(std::env::var("UPSCALE_SHOT").unwrap()).unwrap();
    }
}
