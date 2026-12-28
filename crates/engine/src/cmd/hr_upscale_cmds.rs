//! fork(ai-upscale): Image › AI Upscale (UPSTREAM.md › AI Upscale, docs/fork/ai-upscale.md).
//!
//! - `image.aiUpscale` makes the whole document 2 or 4 times as wide and high. Pictures are redrawn by
//!   a local AI model: Faithful (VOSR 2.0) stays true to the original, Creative (Kandinsky ImageSR
//!   2.0) adds detail of its own. Type, shapes and Vector layers are drawn again from their
//!   vectors (`hr_upscale_layers.rs`). One undo step, as a background job.
//! - `image.aiUpscaleSetup` reports or starts the one-time download of a model.
//! - [`preview`] is the dialog's look at a small part of the image.

use photocraft_doc::{Document, LayerContent};
use photocraft_geom::{Affine, Rect};
use photocraft_ml::{Image, Upscaler};
use serde_json::{Value, json};

use super::hr_upscale_layers::{enlarge, grown};
use super::hr_upscale_pixels::{Enlarge, Tools, supported};
use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

const UPSCALE: &str = "image.aiUpscale";
const SETUP: &str = "image.aiUpscaleSetup";
/// The menu name, History step and job name.
const NAME: &str = "AI Upscale";
/// How freely Creative draws when nothing is said (0 to [`photocraft_ml::MAX_CREATIVITY`]).
pub const CREATIVITY: u32 = 3;
/// The preview's side, original pixels.
pub const PREVIEW: u32 = 128;

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn ready(s: &Session) -> std::result::Result<(), String> {
    let doc = &s.active().ok_or("no document open")?.doc;
    if supported(&doc.pixel_format()) && doc.mode != photocraft_color::ColorMode::Indexed && doc.mode != photocraft_color::ColorMode::Bitmap {
        Ok(())
    } else {
        Err("AI Upscale works on RGB and Grayscale images".into())
    }
}

/// An integer parameter within `range`.
fn whole(cmd: &str, p: &Value, key: &str, range: std::ops::RangeInclusive<u64>, default: u64) -> Result<u64> {
    match p.get(key).filter(|v| !v.is_null()) {
        None => Ok(default),
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0 && *f < 1e15).map(|f| f as u64))
            .filter(|v| range.contains(v))
            .ok_or_else(|| bad(cmd, format!("`{key}` must be a whole number from {} to {}", range.start(), range.end()))),
    }
}

fn model(cmd: &str, p: &Value) -> Result<Upscaler> {
    let creativity = whole(cmd, p, "creativity", 0..=u64::from(photocraft_ml::MAX_CREATIVITY), u64::from(CREATIVITY))? as u32;
    match p.get("mode").filter(|v| !v.is_null()).map(Value::as_str) {
        None | Some(Some("faithful")) => Ok(Upscaler::Faithful),
        Some(Some("creative")) => Ok(Upscaler::Creative { creativity }),
        _ => Err(bad(cmd, "`mode` must be \"faithful\" or \"creative\"")),
    }
}

fn scale(cmd: &str, p: &Value) -> Result<usize> {
    match whole(cmd, p, "scale", 2..=4, 2)? {
        3 => Err(bad(cmd, "`scale` must be 2 or 4")),
        v => Ok(v as usize),
    }
}

fn told(e: photocraft_ml::Error) -> EngineError {
    match e {
        photocraft_ml::Error::Off => EngineError::Other("AI Upscale is not available here (AI models are off)".into()),
        photocraft_ml::Error::NotReady => EngineError::Other("the AI Upscale model is not downloaded yet: download it first".into()),
        photocraft_ml::Error::Failed(why) if why == "cancelled" => EngineError::Cancelled,
        photocraft_ml::Error::Failed(why) => EngineError::Other(format!("AI Upscale failed: {why}")),
    }
}

/// `model` as what enlarges pictures.
fn by(model: Upscaler, seed: u64) -> Box<Enlarge> {
    Box::new(move |img, scale, skip, tick, sink| photocraft_ml::upscaler_run(model, img, scale, seed, skip, tick, sink).map_err(told))
}

fn upscale(s: &mut Session, p: &Value) -> Result<Value> {
    ready(s).map_err(|e| if s.active().is_none() { EngineError::NoDocument } else { bad(UPSCALE, e) })?;
    let (model, scale) = (model(UPSCALE, p)?, scale(UPSCALE, p)?);
    let seed = whole(UPSCALE, p, "seed", 0..=u64::from(u32::MAX), 1)?;
    s.hr_xform_sync();
    let doc = s.active().ok_or(EngineError::NoDocument)?.doc.clone();
    let (w, h) = grown(&doc, scale).ok_or_else(|| bad(UPSCALE, "the enlarged image would be more than 300000 px wide or high"))?;
    crate::image_cmds::check_resample_budget(UPSCALE, &doc, w, h, "")?;
    crate::memory_gate::ensure(&format!("upscale the image to {w} x {h} px"), crate::memory_gate::image_size_need(&doc, w, h))?;
    if photocraft_ml::upscaler_setup(model) != photocraft_ml::GenSetup::Ready {
        return Err(told(if photocraft_ml::enabled() { photocraft_ml::Error::NotReady } else { photocraft_ml::Error::Off }));
    }
    // Masks and transparency need a faithful enlargement whatever the picture gets.
    let planes = photocraft_ml::upscaler_setup(Upscaler::Faithful) == photocraft_ml::GenSetup::Ready;
    crate::jobs::run(
        s,
        NAME,
        true,
        move |ctx| {
            ctx.progress(0.0, NAME);
            let mut doc = Document::clone(&doc);
            let (colour, plane) = (by(model, seed), by(Upscaler::Faithful, seed));
            let mut tools = Tools { colour: &*colour, plane: planes.then_some(&*plane), ctx, total: 1.0, done: std::cell::Cell::new(0.0) };
            let report = enlarge(&mut doc, scale, &mut tools)?;
            Ok((doc, report))
        },
        move |s, (new, report)| {
            let k = scale as f64;
            s.set_sampler_map(Affine { m: [k, 0.0, 0.0, k, 0.0, 0.0] });
            s.edit(NAME, |doc, _| {
                *doc = new;
                Ok(())
            })?;
            // An open editor of a Smart Object's old contents must not write them back.
            if let Some(id) = s.active().map(|d| d.doc.id) {
                s.smart_links.retain(|l| l.parent != id);
            }
            Ok(json!({"width": w, "height": h, "pictures": report.pictures, "plain": report.plain}))
        },
    )
}

fn setup(_s: &mut Session, p: &Value) -> Result<Value> {
    let model = model(SETUP, p)?;
    if p.get("download").and_then(Value::as_bool) == Some(true) {
        photocraft_ml::upscaler_download(model);
    }
    Ok(super::hr_genfill_cmds::setup_json(photocraft_ml::upscaler_setup(model)))
}

/// The part of `doc` the preview shows around `centre`.
pub fn preview_rect(doc: &Document, centre: (i32, i32), side: u32) -> Rect {
    let place = |at: i32, n: u32| {
        let len = side.min(n) as i32;
        let start = at.saturating_sub(len / 2).clamp(0, (n as i32).saturating_sub(len).max(0));
        (start, start + len)
    };
    let ((x0, x1), (y0, y1)) = (place(centre.0, doc.size.width), place(centre.1, doc.size.height));
    Rect::new(x0, y0, x1, y1)
}

/// The pictures of `doc` in `rect` as they look on screen (0–1). Type and shapes are left out: the
/// model never draws those.
pub fn pictures_at(doc: &Document, rect: Rect) -> Vec<[f32; 3]> {
    let mut doc = doc.clone();
    crate::image_cmds::for_each_layer(&mut doc.layers, &mut |l| {
        if matches!(l.content, LayerContent::Text(_) | LayerContent::Shape(_)) {
            l.visible = false;
        }
    });
    let fmt = doc.pixel_format();
    let (grey, linear) = (fmt.mode.color_channels() == 1, fmt.sample == photocraft_color::SampleType::F32);
    let mut px = super::hr_genfill_cmds::rgb_of(&doc, None, rect);
    for p in &mut px {
        let v = if grey { [p[0]; 3] } else { *p };
        *p = v.map(|v| if linear { photocraft_color::convert::linear_to_srgb(v.clamp(0.0, 1.0)) } else { v.clamp(0.0, 1.0) });
    }
    px
}

/// What `model` makes of [`pictures_at`] the [`preview_rect`] around `centre`: `scale` times its
/// size. `cancel` answers true when the result is no longer wanted.
pub fn preview(doc: &Document, centre: (i32, i32), model: Upscaler, scale: usize, cancel: &dyn Fn() -> bool) -> Result<Vec<[f32; 3]>> {
    if !supported(&doc.pixel_format()) || !matches!(scale, 2 | 4) {
        return Err(bad(UPSCALE, "AI Upscale works on RGB and Grayscale images"));
    }
    let rect = preview_rect(doc, centre, PREVIEW);
    // The model sees as much around the part as it does when it upscales the image.
    let seen = match model {
        Upscaler::Faithful => rect,
        Upscaler::Creative { .. } => preview_rect(doc, centre, 1024 / scale as u32),
    };
    let px = pictures_at(doc, seen);
    let (w, h) = (seen.width() as usize, seen.height() as usize);
    let mut big = Vec::with_capacity(w * h * scale * scale);
    let tick = |_: f32| !cancel();
    photocraft_ml::upscaler_run(model, Image { w, h, px: &px }, scale, 1, &|_, _, _| false, &tick, &mut |_, rows| big.extend_from_slice(rows)).map_err(told)?;
    let (dx, dy) = ((rect.x0 - seen.x0).max(0) as usize * scale, (rect.y0 - seen.y0).max(0) as usize * scale);
    let (rw, rh) = (rect.width() as usize * scale, rect.height() as usize * scale);
    Ok((0..rh).flat_map(|y| big.iter().skip((y + dy) * w * scale + dx).take(rw).copied()).collect())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: UPSCALE,
            label: "AI Upscale…",
            menu: &["Image"],
            shortcut: None,
            params: r#"{"scale":2|4=2,"mode":"faithful"|"creative"="faithful","creativity":0..8=3 (creative only: how much new detail),"seed":int=1} → {width,height,pictures (redrawn by the model),plain (pictures it couldn't take, enlarged plainly)} (a background job; needs the model: image.aiUpscaleSetup)"#,
            enabled: ready,
            run: upscale,
            journal: true,
        },
        CommandSpec {
            id: SETUP,
            label: "AI Upscale Setup",
            menu: &[],
            shortcut: None,
            params: r#"{"mode":"faithful"|"creative"="faithful","download":bool=false (start the one-time download, about 2 GB or 5 GB)} → {state:"missing"|"downloading"|"ready"|"failed",bytes?,done?,total?,file?,error?}"#,
            enabled: |_| Ok(()),
            run: setup,
            journal: false,
        },
    ]
}

#[cfg(test)]
#[path = "hr_upscale_tests.rs"]
mod tests;
