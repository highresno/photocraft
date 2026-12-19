//! fork(pixel-effects): Displace's Source row (Magnus, 2026-12-19; UPSTREAM.md › Distort effects).
//!
//! Adding Displace no longer opens the file picker. Its form shows one Source menu: None, the
//! document's layers (read live: painting the chosen layer re-renders the Displace,
//! `engine::cmd::hr_displace_source`), the image a Browse… brought in (kept inside the effect), and
//! Browse… itself. Upstream's Map Document and map path fields stay in the command (agents, old
//! files, actions) but leave the form.
//!
//! Browse… asks the form's host (`dialogs::BROWSE_FIELD` = [`BROWSE`]); Properties and the
//! settings window both draw `hr_fx_props::show_filter`, which calls [`browse_into_effect`].

use serde_json::{Map, Value, json};

use crate::PhotocraftApp;

pub(crate) const DISPLACE: &str = "filter.distort.displace";
/// The `BROWSE_FIELD` value Displace's Browse… sets.
pub(crate) const BROWSE: &str = "displaceMap";
/// The form's list of layers that can be the source: `[{id, name}]`.
const LAYERS: &str = "__displaceLayers";
/// The engine's key for the source layer; `-1` = none chosen.
const SOURCE: &str = "sourceLayer";
/// Image files the picker offers (what the engine opens as a map).
const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "psd", "pcraft", "imagine", "webp", "bmp", "gif"];

/// Whether `key` of `cmd` is drawn as the Source row.
pub(crate) fn is_source(cmd: &str, key: &str) -> bool {
    cmd == DISPLACE && key == SOURCE
}

/// The Displace keys the form leaves out (the Source row stands for them).
pub(crate) fn hidden(cmd: &str, key: &str) -> bool {
    cmd == DISPLACE && matches!(key, "mapDocument" | "mapPath" | "mapLayer" | "mapName")
}

/// Fill a new Displace form: no source yet (so adding it never asks for a file), and the layers
/// of the active document that can be its source (not the layer itself, nor a group holding it).
pub(crate) fn init(app: &PhotocraftApp, command: &str, fields: &mut Map<String, Value>) {
    if command != DISPLACE {
        return;
    }
    fields.entry(SOURCE).or_insert(json!(-1));
    refresh_layers(app, fields);
}

/// Put the current layer list in `fields` (names change; layers come and go).
pub(crate) fn refresh_layers(app: &PhotocraftApp, fields: &mut Map<String, Value>) {
    let Some(st) = app.session.active() else { return };
    let owner = st.active_layer;
    let owner_path = owner.and_then(|id| st.doc.path_of(id));
    let layers: Vec<Value> = st
        .doc
        .walk()
        .into_iter()
        .rev()
        .filter(|(path, _, l)| Some(l.id) != owner && !owner_path.as_ref().is_some_and(|op| op.starts_with(path)))
        .map(|(_, _, l)| json!({"id": l.id.0, "name": l.name}))
        .collect();
    fields.insert(LAYERS.into(), json!(layers));
}

/// The Source row, drawn where the form reaches `sourceLayer`.
/// `col`: the form's label column width.
pub(crate) fn source_row(ui: &mut egui::Ui, f: &mut Map<String, Value>, col: f32) {
    let layers: Vec<(i64, String)> = f
        .get(LAYERS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|l| Some((i64::try_from(l.get("id")?.as_u64()?).ok()?, l.get("name")?.as_str()?.to_string())))
        .collect();
    let file = f.get("mapName").and_then(Value::as_str).filter(|n| !n.is_empty()).map(str::to_string);
    // -1 none, -2 the image kept in the effect, -3 Browse…
    if file.is_some() && f.get(SOURCE).and_then(Value::as_i64).is_none_or(|i| i < 0) {
        // The engine keeps the image while the source is -2 and drops it on -1 (None).
        f.insert(SOURCE.into(), json!(-2));
    }
    let mut cur = f.get(SOURCE).and_then(Value::as_i64).filter(|i| *i >= -2).unwrap_or(-1);
    let before = cur;
    let image = file.as_ref().map(|n| format!("{} {n}", tl!("Image:")));
    let mut choices: Vec<(i64, &str)> = vec![(-1, tl!("None"))];
    choices.extend(layers.iter().map(|(id, name)| (*id, name.as_str())));
    if let Some(image) = &image {
        choices.push((-2, image.as_str()));
    }
    choices.push((-3, tl!("Browse…")));
    ui.horizontal(|ui| {
        crate::widgets::column_label(ui, tl!("Source"), col);
        crate::widgets::dropdown_literal(ui, "hr-displace-source", tl!("Source"), &mut cur, &choices, ui.available_width().min(190.0));
    });
    if cur == before {
        return;
    }
    match cur {
        -3 => {
            f.insert(crate::dialogs::BROWSE_FIELD.into(), json!(BROWSE));
        }
        -2 => {}
        id => {
            // A layer, or None (-1): either way the kept image goes.
            f.insert(SOURCE.into(), json!(id));
            f.remove("mapName");
        }
    }
}

/// Browse… for live Displace `index` of `layer`: pick an image and keep it inside the effect.
pub(crate) fn browse_into_effect(app: &mut PhotocraftApp, layer: u64, index: usize) {
    let initial_dir = crate::file_dialog::last_used_dir(&app.ui.recent_files);
    let extensions = Some(EXTENSIONS.iter().map(|e| (*e).to_string()).collect());
    let request = crate::file_dialog::FileDialogRequest::Open { multiple: false, initial_dir, extensions };
    let r = app.ask_file(request, move |app, answer| {
        let path = match answer {
            crate::file_dialog::FileDialogAnswer::Paths(mut paths) if !paths.is_empty() => paths.remove(0),
            crate::file_dialog::FileDialogAnswer::Contents(..) | crate::file_dialog::FileDialogAnswer::ContentsMany(_) => {
                return Err("open the image as a document and pick it as a layer instead".into());
            }
            _ => return Err(crate::file_dialog::CANCELLED.into()),
        };
        let params = app
            .session
            .active()
            .and_then(|st| st.doc.layer(photocraft_doc::LayerId(layer)))
            .and_then(|l| l.filter_stack())
            .and_then(|sm| sm.smart_filters.get(index))
            .map(|f| f.params.clone())
            .ok_or("the effect is gone")?;
        let params = photocraft_engine::cmd::hr_displace_source::with_file(&params, &path).map_err(|e| e.to_string())?;
        app.run("layer.smartFilter.setParams", json!({"layer": layer, "index": index, "params": params, "replace": true}))
    });
    if let Err(e) = r
        && e != crate::file_dialog::CANCELLED
    {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}
