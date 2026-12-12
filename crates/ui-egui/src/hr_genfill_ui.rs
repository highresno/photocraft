//! fork(generative-fill): Generative Fill in the contextual task bar and the Properties panel (UPSTREAM.md ›
//! Generative Fill). The engine does the work (`image.generativeFill`, `image.generativeVariant`,
//! `image.generativeSetup`); this draws:
//!
//! - with a selection: a prompt field, Reference (layers whose look guides the result), Fast/Best
//!   and Generate. Before the model is downloaded, Generate becomes "Download (9 GB)" and then a
//!   progress line.
//! - with a Generative layer active: ‹ n / N › to step through its variants, its prompt to edit,
//!   and Regenerate (a new seed with the prompt in the field).
//! - in Properties for a Generative layer: the same, plus the variant buttons.

use photocraft_doc::Layer;
use photocraft_engine::cmd::hr_genfill_cmds::{generative_info, is_generative};
use photocraft_ml::GenSetup;
use serde_json::{Value, json};

use crate::PhotocraftApp;

const FILL: &str = "image.generativeFill";
const VARIANT: &str = "image.generativeVariant";
const MORE: &str = "image.generativeMore";
const EXPAND: &str = "image.generativeExpand";
const CLOUD_KEY: &str = "image.generativeCloudKey";
const LOCAL: &str = "local";

fn report(app: &mut PhotocraftApp, r: Result<Value, String>) {
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// fork(generative-fill): once a frame: starts the job that makes a new Generative layer's remaining variants
/// (the first shows at once), and keeps frames coming while it adds them.
pub fn tick(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let Some(doc) = app.session.active().map(|d| d.doc.id) else { return };
    if let Some(layer) = photocraft_engine::cmd::hr_genfill_cmds::take_queued(doc) {
        let r = app.run(MORE, json!({"layer": layer}));
        report(app, r);
    }
    if let Some((id, _)) = active_generative(app)
        && photocraft_engine::cmd::hr_genfill_cmds::making(id).is_some()
    {
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }
}

/// "Making variant 2 of 4…" while a layer's later variants are on their way.
fn making_label(ui: &mut egui::Ui, id: u64) {
    if let Some((done, want)) = photocraft_engine::cmd::hr_genfill_cmds::making(id) {
        ui.label(egui::RichText::new(format!("{} {} {} {want}…", tl!("Making variant"), (done + 1).min(want), tl!("of"))).small().weak())
            .on_hover_text(tl!("Esc stops; the variants already made stay"));
    }
}

/// The active layer when it is a Generative layer: (id, its info).
fn active_generative(app: &PhotocraftApp) -> Option<(u64, Value)> {
    let st = app.session.active()?;
    let l = st.doc.layer(st.active_layer?)?;
    Some((l.id.0, generative_info(l)?))
}

fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1e9)
}

/// The model menu: this PC or a cloud model with the user's own API key.
pub(crate) fn model_picker(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let mut options = vec![(LOCAL.to_string(), tl!("This PC").to_string(), tl!("FLUX 3 Image Klein on this computer: free and private").to_string())];
    for (id, name) in photocraft_ml::CLOUD_PROVIDERS {
        let tip = if photocraft_ml::cloud_has_key(id) {
            tl!("Cloud model with your API key (paid per image by the provider)")
        } else {
            tl!("Cloud model: needs your API key")
        };
        options.push(((*id).to_string(), (*name).to_string(), tip.to_string()));
    }
    let opts: Vec<(String, &str, &str)> = options.iter().map(|(a, b, c)| (a.clone(), b.as_str(), c.as_str())).collect();
    crate::widgets::dropdown_with_tooltips(ui, "hr-gen-model", "", &mut app.ui.tool_options.hr_gen_model, &opts, 120.0);
}

/// A cloud model without a key: a button that opens a small form to paste one.
fn key_button(app: &mut PhotocraftApp, ui: &mut egui::Ui, provider: &str) {
    let r = crate::widgets::secondary_button(ui, tl!("Add API key"), 0.0)
        .on_hover_text(tl!("Paste your API key for this cloud model. It is saved on this computer only."));
    let field = egui::Id::unique("hr-gen-key").with(provider);
    egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(280.0);
        ui.label(tl!("API key"));
        let mut text: String = ui.ctx().data(|d| d.get_temp(field)).unwrap_or_default();
        ui.add(egui::TextEdit::singleline(&mut text).password(true).desired_width(260.0));
        ui.ctx().data_mut(|d| d.insert_temp(field, text.clone()));
        let hint = match provider {
            "flux-fill" => tl!("From your Black Forest Labs account (api.bfl.ai)."),
            _ => tl!("From Google AI Studio (Gemini API)."),
        };
        ui.label(egui::RichText::new(hint).small().weak());
        if crate::widgets::primary_button(ui, tl!("Save"), 0.0).clicked() && !text.trim().is_empty() {
            let r = app.run(CLOUD_KEY, json!({"provider": provider, "key": text.trim()}));
            ui.ctx().data_mut(|d| d.remove::<String>(field));
            report(app, r);
            ui.close();
        }
    });
}

/// fork(generative-fill): the Remove tool's Cloud AI without a key: Add API key for the cloud model
/// chosen for Generative Fill (FLUX Fill when that is This PC), so the key can be added right there.
pub(crate) fn remove_key_button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if photocraft_ml::CLOUD_PROVIDERS.iter().any(|(id, _)| photocraft_ml::cloud_has_key(id)) {
        return;
    }
    let chosen = app.ui.tool_options.hr_gen_model.clone();
    let provider = photocraft_ml::CLOUD_PROVIDERS.iter().map(|(id, _)| *id).find(|id| *id == chosen).unwrap_or("flux-fill");
    key_button(app, ui, provider);
}

/// Generate / Download / progress, depending on the model's state. Returns whether Generate was
/// pressed.
fn go_button(app: &mut PhotocraftApp, ui: &mut egui::Ui, label: &str) -> bool {
    // fork(generative-fill): a cloud model needs only its key.
    let model = app.ui.tool_options.hr_gen_model.clone();
    if model != LOCAL {
        if photocraft_ml::cloud_has_key(&model) {
            return crate::widgets::primary_button(ui, label, 0.0).clicked();
        }
        key_button(app, ui, &model);
        return false;
    }
    match photocraft_ml::gen_setup() {
        GenSetup::Ready => crate::widgets::primary_button(ui, label, 0.0).clicked(),
        GenSetup::Missing { bytes } => {
            let r = crate::widgets::secondary_button(ui, &format!("{} ({})", tl!("Download model"), gb(bytes)), 0.0).on_hover_text(tl!(
                "Generative Fill runs on this PC. It needs FLUX 3 Image Klein (FLUX Kommunity License: free for personal use), a text encoder and stable-diffusion.cpp, downloaded once."
            ));
            if r.clicked() {
                let r = app.run("image.generativeSetup", json!({"download": true}));
                report(app, r);
            }
            false
        }
        GenSetup::Downloading { done, total, file } => {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            let pct = if total > 0 { (done as f64 / total as f64 * 100.0).min(99.0) } else { 0.0 };
            ui.label(format!("{} {pct:.0}% ({} / {})", tl!("Downloading model"), gb(done), gb(total))).on_hover_text(file);
            false
        }
        GenSetup::Failed(why) => {
            let r = crate::widgets::secondary_button(ui, tl!("Retry download"), 0.0).on_hover_text(why.clone());
            if r.clicked() {
                let r = app.run("image.generativeSetup", json!({"download": true}));
                report(app, r);
            }
            // fork(generative-fill): said once per failure, so the status bar's other messages still show.
            let told = egui::Id::unique("hr-gen-download-failed");
            if ui.ctx().data(|d| d.get_temp::<String>(told)).as_deref() != Some(why.as_str()) {
                app.ui.status = format!("{}: {why}", tl!("Generative Fill download failed"));
                app.ui.status_error = true;
                ui.ctx().data_mut(|d| d.insert_temp(told, why));
            }
            false
        }
    }
}

/// The Reference button and its list of layers to guide the result.
pub(crate) fn reference_button(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let count = app.ui.tool_options.hr_gen_refs.len();
    let label = if count == 0 { tl!("Reference").to_string() } else { format!("{} ({count})", tl!("Reference")) };
    let t = crate::theme::Tokens::get(ui.ctx());
    let mut atoms = egui::Atoms::default();
    atoms.push_right(crate::icons::image("image", 16.0, t.icon));
    atoms.push_right(label);
    let r = ui.add(egui::Button::new(atoms)).on_hover_text(tl!("Layers whose look guides the result (up to 9)"));
    let layers: Vec<(u64, String)> = app
        .session
        .active()
        .map(|st| {
            st.doc
                .walk()
                .into_iter()
                .filter(|(_, _, l)| (!is_generative(l) && l.surface().is_some()) || matches!(l.content, photocraft_doc::LayerContent::Smart(_)))
                .map(|(_, _, l)| (l.id.0, l.name.clone()))
                .collect()
        })
        .unwrap_or_default();
    egui::Popup::menu(&r).show(|ui| {
        ui.set_min_width(200.0);
        if layers.is_empty() {
            ui.label(tl!("No layers to use"));
        }
        for (id, name) in layers.iter().rev() {
            let mut on = app.ui.tool_options.hr_gen_refs.contains(id);
            if ui.checkbox(&mut on, name.as_str()).changed() {
                let refs = &mut app.ui.tool_options.hr_gen_refs;
                refs.retain(|x| x != id);
                if on && refs.len() < 9 {
                    refs.push(*id);
                }
            }
        }
    });
    // Forget layers that are gone.
    app.ui.tool_options.hr_gen_refs.retain(|id| layers.iter().any(|(l, _)| l == id));
}

pub(crate) fn quality(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    crate::widgets::dropdown_with_tooltips(
        ui,
        "hr-gen-quality",
        "",
        &mut app.ui.tool_options.hr_gen_quality,
        &[
            ("fast".to_string(), tl!("Fast"), tl!("About 20 seconds a variant")),
            ("best".to_string(), tl!("Best"), tl!("More detail, about a minute a variant")),
        ],
        70.0,
    );
}

/// fork(generative-fill): how many variants to make, 1–8 (one setting for the task bar and Properties).
pub(crate) fn variants_picker(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    let fast = app.ui.tool_options.hr_gen_quality != "best";
    let options: Vec<(u32, String, String)> = (1..=8u32)
        .map(|n| {
            let label = if n == 1 { tl!("1 variant").to_string() } else { format!("{n} {}", tl!("variants")) };
            let secs = n * if fast { 20 } else { 60 };
            let tip = if secs < 120 { format!("{} {secs} {}", tl!("About"), tl!("seconds")) } else { format!("{} {} {}", tl!("About"), secs.div_ceil(60), tl!("minutes")) };
            (n, label, tip)
        })
        .collect();
    let opts: Vec<(u32, &str, &str)> = options.iter().map(|(n, l, t)| (*n, l.as_str(), t.as_str())).collect();
    let v = &mut app.ui.tool_options.hr_gen_variants;
    *v = (*v).clamp(1, 8);
    crate::widgets::dropdown_with_tooltips(ui, "hr-gen-variants", "", v, &opts, 90.0);
}

fn params(app: &PhotocraftApp, layer: Option<u64>) -> Value {
    let o = &app.ui.tool_options;
    let mut p = json!({"prompt": o.hr_gen_prompt, "quality": o.hr_gen_quality, "variants": o.hr_gen_variants.clamp(1, 8), "references": o.hr_gen_refs, "model": o.hr_gen_model});
    if let Some(id) = layer {
        p["layer"] = json!(id);
    }
    p
}

/// Loads a Generative layer's prompt into the field when it becomes the active layer.
fn sync_prompt(app: &mut PhotocraftApp, ui: &egui::Ui, layer: u64, info: &Value) {
    let key = egui::Id::unique("hr-gen-loaded-layer");
    let loaded: Option<u64> = ui.ctx().data(|d| d.get_temp(key));
    if loaded != Some(layer) {
        if let Some(p) = info.get("prompt").and_then(Value::as_str) {
            app.ui.tool_options.hr_gen_prompt = p.to_string();
        }
        if let Some(q) = info.get("quality").and_then(Value::as_str) {
            app.ui.tool_options.hr_gen_quality = q.to_string();
        }
        if let Some(m) = info.get("model").and_then(Value::as_str) {
            app.ui.tool_options.hr_gen_model = m.to_string();
        }
        ui.ctx().data_mut(|d| d.insert_temp(key, layer));
    }
}

fn prompt_field(app: &mut PhotocraftApp, ui: &mut egui::Ui, width: f32) -> bool {
    let r = ui.add(
        egui::TextEdit::singleline(&mut app.ui.tool_options.hr_gen_prompt)
            .hint_text(tl!("Describe what to add, or leave empty to remove"))
            .desired_width(width)
            .char_limit(2000),
    );
    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// The task bar's Generative Fill controls (a selection, or a Generative layer active); whether
/// it drew any.
pub fn bar(app: &mut PhotocraftApp, ui: &mut egui::Ui, selection: bool) -> bool {
    let generative = active_generative(app);
    if !selection && generative.is_none() {
        return false;
    }
    if let Some((id, info)) = generative.as_ref().filter(|_| !selection) {
        let t = crate::theme::Tokens::get(ui.ctx());
        ui.add(crate::icons::image("sparkles", 16.0, t.accent));
        sync_prompt(app, ui, *id, info);
        variant_stepper(app, ui, *id, info);
        making_label(ui, *id);
        crate::widgets::vline(ui, 20.0);
        let enter = prompt_field(app, ui, 220.0);
        variants_picker(app, ui);
        model_picker(app, ui);
        quality(app, ui);
        if go_button(app, ui, tl!("Regenerate")) || enter {
            let r = app.run(FILL, params(app, Some(*id)));
            report(app, r);
        }
        if crate::widgets::secondary_button(ui, tl!("Expand…"), 0.0).on_hover_text(tl!("Generative Expand: grow the canvas and paint the new area")).clicked()
        {
            crate::dialogs::open_command_dialog(app, EXPAND, "Generative Expand…");
        }
        return true;
    }
    // fork(generative-fill): with a selection the bar keeps only the prompt; Reference, model, quality and the
    // model's setup sit in the selection tools' options (`hr_selection_options`). The sparkle (before
    // the field) and Enter generate.
    let go = crate::icons::button_with_icon_size_tip(ui, "sparkles", crate::widgets::task_bar::BUTTON, 16.0, false, tl!("Generate (Enter)"), true).clicked();
    let enter = prompt_field(app, ui, 320.0);
    variants_picker(app, ui);
    if go || enter {
        if ready(app) {
            let r = app.run(FILL, params(app, None));
            report(app, r);
        } else {
            app.ui.status = tl!("Set up the Generative Fill model first: its button is in the tool options at the top").to_string();
            app.ui.status_error = true;
        }
    }
    true
}

/// Whether Generate can run now with the chosen model (downloaded, or a cloud key saved).
fn ready(app: &PhotocraftApp) -> bool {
    let model = &app.ui.tool_options.hr_gen_model;
    if model != LOCAL {
        return photocraft_ml::cloud_has_key(model);
    }
    matches!(photocraft_ml::gen_setup(), GenSetup::Ready)
}

/// fork(generative-fill): the model's setup in the selection tools' options: Add API key, Download model, its
/// progress or Retry; nothing once Generate can run (the task bar's sparkle generates).
pub(crate) fn setup_controls(app: &mut PhotocraftApp, ui: &mut egui::Ui) {
    if !ready(app) {
        let _ = go_button(app, ui, tl!("Generate"));
    }
}

/// ‹ n / N › over a Generative layer's variants.
fn variant_stepper(app: &mut PhotocraftApp, ui: &mut egui::Ui, id: u64, info: &Value) {
    let pick = info.get("pick").and_then(Value::as_u64).unwrap_or(0) as usize;
    let cached = info.get("cached").and_then(Value::as_u64).unwrap_or(0) as usize;
    let total = info.get("count").and_then(Value::as_u64).unwrap_or(1) as usize;
    let mut go = None;
    ui.add_enabled_ui(cached > 1, |ui| {
        if ui.button("‹").on_hover_text(tl!("Previous variant")).clicked() {
            go = Some((pick + cached - 1) % cached.max(1));
        }
        ui.label(format!("{} / {}", pick + 1, if cached > 0 { cached } else { total }));
        if ui.button("›").on_hover_text(tl!("Next variant")).clicked() {
            go = Some((pick + 1) % cached.max(1));
        }
    });
    if let Some(k) = go {
        let r = app.run(VARIANT, json!({"layer": id, "index": k}));
        report(app, r);
    }
}

/// The Properties panel's section for a Generative layer; whether `layer` is one.
pub fn properties(app: &mut PhotocraftApp, ui: &mut egui::Ui, layer: &Layer) -> bool {
    let Some(info) = generative_info(layer) else { return false };
    let id = layer.id.0;
    sync_prompt(app, ui, id, &info);
    ui.add_space(6.0);
    crate::widgets::hairline(ui);
    ui.add_space(6.0);
    let t = crate::theme::Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        ui.add(crate::icons::image("sparkles", 14.0, t.accent));
        ui.strong(tl!("Generative layer"));
    });
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tl!("Prompt")).small().weak());
    let enter = prompt_field(app, ui, ui.available_width());
    let pick = info.get("pick").and_then(Value::as_u64).unwrap_or(0) as usize;
    let cached = info.get("cached").and_then(Value::as_u64).unwrap_or(0) as usize;
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tl!("Variants")).small().weak());
    making_label(ui, id);
    if cached > 0 {
        let mut go = None;
        ui.horizontal_wrapped(|ui| {
            for k in 0..cached {
                if ui.selectable_label(k == pick, format!("{}", k + 1)).clicked() && k != pick {
                    go = Some(k);
                }
            }
        });
        if let Some(k) = go {
            let r = app.run(VARIANT, json!({"layer": id, "index": k}));
            report(app, r);
        }
    } else {
        ui.label(egui::RichText::new(tl!("Kept until the app closes. Regenerate to make new ones.")).small().weak());
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tl!("Model")).small().weak());
        model_picker(app, ui);
    });
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tl!("Quality")).small().weak());
        quality(app, ui);
    });
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tl!("Make")).small().weak());
        variants_picker(app, ui);
    });
    if let Some(seed) = info.get("seed").and_then(Value::as_u64) {
        ui.label(egui::RichText::new(format!("{} {seed}", tl!("Seed"))).small().weak());
    }
    ui.add_space(4.0);
    if go_button(app, ui, tl!("Regenerate")) || enter {
        let r = app.run(FILL, params(app, Some(id)));
        report(app, r);
    }
    ui.add_space(4.0);
    ui.label(egui::RichText::new(tl!("The pixels below are never changed. Hide or delete this layer to go back.")).small().weak());
    true
}
