//! fork(generative-fill): Generative Fill (UPSTREAM.md › Generative Fill).
//!
//! - `image.generativeFill` repaints the selection from a prompt with a local AI model (FLUX 3
//!   Image Klein through stable-diffusion.cpp, `photocraft_ml::generate`). An empty prompt removes
//!   what is selected. A crop around the selection (half its size again on every side) is scaled
//!   to about one megapixel (Fast) or 1.6 MP (Best), the model makes 1–8 variants, and the first
//!   goes into a new **Generative layer** above the active layer, visible only where the selection
//!   was. With `"layer"` it regenerates an existing Generative layer (new prompt or seed) in place.
//! - `image.generativeVariant` shows another of the layer's variants (saved with it, [`photocraft_doc::hr_variants`]).
//! - `image.generativeSetup` reports or starts the one-time model download (about 9 GB).
//!
//! The layer remembers its prompt, seed, quality and crop in its XMP packet (saved with the
//! file), so it can be regenerated after reopening. The pixels below are never changed.

use std::sync::{Arc, Mutex, PoisonError};

use photocraft_color::{ColorMode, PixelFormat};
use photocraft_doc::hr_variants::HrVariants;
use photocraft_doc::{Document, Layer, LayerId};
use photocraft_geom::Rect;
use photocraft_raster::from_rgba_into;
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

const FILL: &str = "image.generativeFill";
const VARIANT: &str = "image.generativeVariant";
const SETUP: &str = "image.generativeSetup";
const MORE: &str = "image.generativeMore";
const EXPAND: &str = "image.generativeExpand";
const CLOUD_KEY: &str = "image.generativeCloudKey";
/// The model ids: this PC, or a cloud model (`photocraft_ml::CLOUD_PROVIDERS`).
const LOCAL: &str = "local";
const HISTORY: &str = "Generative Fill";
const EXPAND_HISTORY: &str = "Generative Expand";

/// Pixels the model works at: Fast and Best.
const FAST_PX: f64 = 1_000_000.0;
const BEST_PX: f64 = 1_600_000.0;
/// Sampling steps: Fast and Best (fork: FLUX Klein's documented default is 16).
const FAST_STEPS: u32 = 16;
const BEST_STEPS: u32 = 28;
/// Largest crop we read from the document (its side), so a huge selection can't exhaust memory.
const MAX_CROP_SIDE: u32 = 12_000;
/// Width of the ring outside the selection where the colour drift is measured, model pixels.
const RING: usize = 4;
/// Generative layers whose newest variants wait for [`keep_variants`].
const CACHE: usize = 8;
const XMP_NS: &str = "https://highres.no/ns/photo-genfill/1.0/";

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document open".into())
}

// ---------------------------------------------------------------------------------------------
// What a Generative layer remembers

#[derive(Clone, Debug, PartialEq)]
struct Meta {
    prompt: String,
    seed: u64,
    count: u32,
    best: bool,
    crop: Rect,
    pick: usize,
    /// fork(generative-fill): "local" or a cloud model id.
    model: String,
}

impl Meta {
    fn to_json(&self) -> Value {
        json!({"v": 1, "prompt": self.prompt, "seed": self.seed, "count": self.count, "quality": if self.best { "best" } else { "fast" },
               "crop": [self.crop.x0, self.crop.y0, self.crop.x1, self.crop.y1], "pick": self.pick, "model": self.model})
    }

    fn from_json(v: &Value) -> Option<Self> {
        let c: Vec<i32> = v.get("crop")?.as_array()?.iter().filter_map(|x| x.as_i64().and_then(|x| i32::try_from(x).ok())).collect();
        let [x0, y0, x1, y1] = <[i32; 4]>::try_from(c).ok()?;
        Some(Self {
            prompt: v.get("prompt")?.as_str()?.to_string(),
            seed: v.get("seed")?.as_u64()?,
            count: u32::try_from(v.get("count")?.as_u64()?).ok()?.clamp(1, 8),
            best: v.get("quality").and_then(Value::as_str) == Some("best"),
            crop: Rect::new(x0, y0, x1, y1),
            pick: v.get("pick").and_then(Value::as_u64).map_or(0, |p| p as usize),
            model: v.get("model").and_then(Value::as_str).filter(|m| valid_model(m)).unwrap_or(LOCAL).to_string(),
        })
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;").replace('\n', "&#10;")
}

fn xml_unescape(s: &str) -> String {
    s.replace("&#10;", "\n").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn meta_xmp(m: &Meta) -> String {
    format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:hrgen=\"{XMP_NS}\" hrgen:data=\"{}\"/></rdf:RDF></x:xmpmeta>",
        xml_escape(&m.to_json().to_string())
    )
}

fn meta_of(l: &Layer) -> Option<Meta> {
    let x = l.xmp.as_deref()?;
    let start = x.find("hrgen:data=\"")? + "hrgen:data=\"".len();
    let end = start + x.get(start..)?.find('"')?;
    let v: Value = serde_json::from_str(&xml_unescape(x.get(start..end)?)).ok()?;
    Meta::from_json(&v)
}

/// Whether `l` is a Generative layer (for the UI: Properties and the task bar).
pub fn is_generative(l: &Layer) -> bool {
    meta_of(l).is_some()
}

/// A Generative layer's prompt, seed, quality, variant count and the variant shown (for the UI).
pub fn generative_info(l: &Layer) -> Option<Value> {
    let m = meta_of(l)?;
    let mut v = m.to_json();
    v["cached"] = json!(variants_of(l).map_or(0, |v| v.images.len()));
    Some(v)
}

// ---------------------------------------------------------------------------------------------
// Variants

/// The variants made last, by layer: the job that makes the later ones ([`more`]) has no document to
/// put them in, so [`keep_variants`] moves them into the layer.
static VARIANTS: Mutex<Vec<(LayerId, HrVariants)>> = Mutex::new(Vec::new());

fn cache_put(id: LayerId, v: HrVariants) {
    let mut g = VARIANTS.lock().unwrap_or_else(PoisonError::into_inner);
    g.retain(|x| x.0 != id);
    g.push((id, v));
    let excess = g.len().saturating_sub(CACHE);
    g.drain(..excess);
}

/// Adds a later variant to `id`'s variants, if they are still from the run with `seed`.
fn cache_append(id: LayerId, seed: u64, img: Arc<Vec<u8>>) -> Option<()> {
    let mut g = VARIANTS.lock().unwrap_or_else(PoisonError::into_inner);
    let (_, v) = g.iter_mut().find(|x| x.0 == id && x.1.seed == seed)?;
    v.images.push(img);
    Some(())
}

fn cached_count(id: LayerId) -> usize {
    VARIANTS.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|x| x.0 == id).map_or(0, |x| x.1.images.len())
}

/// The variants of the run `l` shows: those saved with it, or the newer list its job is adding to.
fn variants_of(l: &Layer) -> Option<HrVariants> {
    let seed = meta_of(l)?.seed;
    let made = VARIANTS.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|x| x.0 == l.id && x.1.seed == seed).map(|x| x.1.clone());
    let saved = l.hr_variants.as_deref().filter(|v| v.seed == seed);
    match (made, saved) {
        (Some(m), Some(s)) if s.images.len() >= m.images.len() => Some(s.clone()),
        (None, s) => s.cloned(),
        (m, _) => m,
    }
}

/// Puts variants made since into their layers, so they are saved with the file. No History step of
/// their own: they belong to the fill that asked for them.
pub fn keep_variants(s: &mut Session) {
    fn newer(l: &Layer, out: &mut Vec<(LayerId, HrVariants)>) {
        if let Some(v) = variants_of(l).filter(|v| l.hr_variants.as_deref() != Some(v)) {
            out.push((l.id, v));
        }
        l.children().into_iter().flatten().for_each(|c| newer(c, out));
    }
    if VARIANTS.lock().unwrap_or_else(PoisonError::into_inner).is_empty() {
        return;
    }
    let Some(d) = s.active_mut() else { return };
    let mut found = Vec::new();
    d.doc.layers.iter().for_each(|l| newer(l, &mut found));
    if found.is_empty() {
        return;
    }
    let doc = Arc::make_mut(&mut d.doc);
    for (id, v) in found {
        if let Some(l) = doc.layer_mut(id) {
            l.hr_variants = Some(Arc::new(v));
        }
    }
}

/// A variant as the layer keeps it.
fn encode_variant(img: &[[f32; 3]], w: usize, h: usize) -> Result<Arc<Vec<u8>>> {
    use photocraft_codecs::{ChannelLayout, EncodeOptions, Format, Image};
    let fail = |e: photocraft_codecs::CodecError| EngineError::Other(format!("couldn't keep the variant: {e}"));
    let bytes = img.iter().flatten().map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect();
    let img = Image::from_u8(u32::try_from(w).unwrap_or(0), u32::try_from(h).unwrap_or(0), ChannelLayout::Rgb, bytes).map_err(fail)?;
    photocraft_codecs::encode(&img, Format::Png, &EncodeOptions::default()).map(Arc::new).map_err(fail)
}

fn decode_variant(png: &[u8]) -> Option<(Vec<[f32; 3]>, usize, usize)> {
    use photocraft_codecs::{ChannelLayout, SampleType};
    let img = photocraft_codecs::decode(png).ok().filter(|i| i.layout() == ChannelLayout::Rgb && i.sample_type() == SampleType::U8)?;
    let px = img.data().chunks_exact(3).map(|p| [0, 1, 2].map(|i| f32::from(p.get(i).copied().unwrap_or(0)) / 255.0)).collect();
    Some((px, img.width() as usize, img.height() as usize))
}

// ---------------------------------------------------------------------------------------------
// Pixels

/// Bilinear resize of RGB pixels.
fn resize(px: &[[f32; 3]], w: usize, h: usize, ow: usize, oh: usize) -> Vec<[f32; 3]> {
    let mut out = vec![[0.0f32; 3]; ow.saturating_mul(oh)];
    if w == 0 || h == 0 || px.len() < w * h {
        return out;
    }
    let at = |x: usize, y: usize| px.get(y * w + x).copied().unwrap_or([0.0; 3]);
    let (sx, sy) = (w as f32 / ow.max(1) as f32, h as f32 / oh.max(1) as f32);
    for oy in 0..oh {
        let fy = ((oy as f32 + 0.5) * sy - 0.5).clamp(0.0, (h - 1) as f32);
        let (y0, ty) = (fy as usize, fy.fract());
        let y1 = (y0 + 1).min(h - 1);
        for ox in 0..ow {
            let fx = ((ox as f32 + 0.5) * sx - 0.5).clamp(0.0, (w - 1) as f32);
            let (x0, tx) = (fx as usize, fx.fract());
            let x1 = (x0 + 1).min(w - 1);
            let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
            if let Some(o) = out.get_mut(oy * ow + ox) {
                for k in 0..3 {
                    o[k] = (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty;
                }
            }
        }
    }
    out
}

/// Coverage (`0..1`, `w × h`) resized to `ow × oh` as a hole: a model cell is repainted when any
/// part of the selection reaches it.
fn hole_of(cov: &[f32], w: usize, h: usize, ow: usize, oh: usize) -> Vec<bool> {
    let mut out = vec![false; ow * oh];
    for y in 0..h {
        let oy = (y * oh / h.max(1)).min(oh.saturating_sub(1));
        for x in 0..w {
            if cov.get(y * w + x).is_some_and(|c| *c > 0.02)
                && let Some(o) = out.get_mut(oy * ow + (x * ow / w.max(1)).min(ow.saturating_sub(1)))
            {
                *o = true;
            }
        }
    }
    // A few cells more, so the model also redraws the selection's soft edge.
    let grown = out.clone();
    for y in 0..oh {
        for x in 0..ow {
            let near = (y.saturating_sub(2)..(y + 3).min(oh))
                .any(|yy| (x.saturating_sub(2)..(x + 3).min(ow)).any(|xx| grown.get(yy * ow + xx).copied().unwrap_or(false)));
            if near && let Some(o) = out.get_mut(y * ow + x) {
                *o = true;
            }
        }
    }
    out
}

/// Takes out the mean colour difference between `img` and `src` on a ring just outside the hole.
fn correct_shift(w: usize, h: usize, src: &[[f32; 3]], hole: &[bool], img: &mut [[f32; 3]]) {
    let (mut sum, mut n) = ([0.0f64; 3], 0usize);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if hole.get(i).copied().unwrap_or(true) {
                continue;
            }
            let near = (y.saturating_sub(RING)..(y + RING + 1).min(h))
                .any(|yy| (x.saturating_sub(RING)..(x + RING + 1).min(w)).any(|xx| hole.get(yy * w + xx).copied().unwrap_or(false)));
            if near && let (Some(s), Some(g)) = (src.get(i), img.get(i)) {
                for k in 0..3 {
                    sum[k] += f64::from(s[k] - g[k]);
                }
                n += 1;
            }
        }
    }
    if n == 0 {
        return;
    }
    let shift = sum.map(|v| (v / n as f64) as f32);
    for p in img.iter_mut() {
        for k in 0..3 {
            p[k] = (p[k] + shift[k]).clamp(0.0, 1.0);
        }
    }
}

/// The model size for a crop: about `target` pixels, each side a multiple of 16 (≥ 256).
fn model_size(cw: u32, ch: u32, target: f64) -> (usize, usize) {
    let scale = (target / (f64::from(cw) * f64::from(ch)).max(1.0)).sqrt();
    let snap = |v: u32| (((f64::from(v) * scale / 16.0).round() as usize) * 16).clamp(256, 2048);
    (snap(cw), snap(ch))
}

/// The crop around `sel`: half its size again on every side (at least 64 px), on the canvas.
fn crop_for(sel: Rect, canvas: Rect) -> Rect {
    let m = (sel.width().max(sel.height()) / 2).max(64);
    sel.inflate(i32::try_from(m).unwrap_or(i32::MAX)).intersect(&canvas)
}

// ---------------------------------------------------------------------------------------------
// The commands

struct Plan {
    doc: Arc<Document>,
    crop: Rect,
    /// Selection coverage over the crop.
    coverage: Vec<f32>,
    meta: Meta,
    refs: Vec<LayerId>,
    /// The Generative layer being regenerated (hidden while sampling).
    replace: Option<LayerId>,
    anchor: Option<LayerId>,
}

fn valid_model(m: &str) -> bool {
    m == LOCAL || photocraft_ml::CLOUD_PROVIDERS.iter().any(|(id, _)| *id == m)
}

fn model_param(cmd: &str, p: &Value) -> Result<Option<String>> {
    match p.get("model") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(m)) if valid_model(m.trim()) => Ok(Some(m.trim().to_string())),
        Some(_) => Err(bad(cmd, "`model` must be \"local\", \"flux-fill\" or \"nano-banana\"")),
    }
}

fn seed_from(p: &Value) -> u64 {
    p.get("seed")
        .and_then(Value::as_u64)
        .unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) & 0x7fff_ffff)
}

fn plan(s: &Session, p: &Value) -> Result<Plan> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let doc = d.doc.clone();
    if doc.pixel_format().mode != ColorMode::Rgb {
        return Err(bad(FILL, "Generative Fill needs an RGB document (Image › Mode › RGB Color)"));
    }
    let prompt = match p.get("prompt") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(t.chars().take(2000).collect::<String>()),
        Some(_) => return Err(bad(FILL, "`prompt` must be a string")),
    };
    let count = match p.get("variants") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().filter(|n| (1..=8).contains(n)).ok_or_else(|| bad(FILL, "`variants` must be 1 to 8"))? as u32),
    };
    let best = match p.get("quality").and_then(Value::as_str) {
        None => None,
        Some("fast") => Some(false),
        Some("best") => Some(true),
        Some(q) => return Err(bad(FILL, format!("`quality` must be fast or best, not {q:?}"))),
    };
    let refs: Vec<LayerId> = match p.get("references") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().map(|v| v.as_u64().map(LayerId).ok_or_else(|| bad(FILL, "`references` must be layer ids"))).collect::<Result<_>>()?,
        Some(_) => return Err(bad(FILL, "`references` must be a list of layer ids")),
    };
    let model = model_param(FILL, p)?;
    if refs.len() > 9 {
        return Err(bad(FILL, "at most 9 reference images"));
    }
    for r in &refs {
        if doc.layer(*r).is_none() {
            return Err(bad(FILL, format!("no reference layer {}", r.0)));
        }
    }
    let canvas = doc.bounds();

    // Regenerate a Generative layer.
    if let Some(id) = p.get("layer").filter(|v| !v.is_null()) {
        let id = LayerId(id.as_u64().ok_or_else(|| bad(FILL, "`layer` must be a layer id"))?);
        let l = doc.layer(id).ok_or_else(|| bad(FILL, format!("no layer {}", id.0)))?;
        let old = meta_of(l).ok_or_else(|| bad(FILL, "that layer is not a Generative layer"))?;
        let crop = old.crop.intersect(&canvas);
        if crop.is_empty() {
            return Err(bad(FILL, "the Generative layer's area is outside the canvas"));
        }
        // fork(generative-fill): the area is the layer's mask (the selection it was made from, as the user may have
        // painted it); layers made before the soft edge keep it in their alpha.
        let coverage: Vec<f32> = if let Some(m) = l.mask.as_ref() {
            let n = m.surface.channels().max(1);
            m.surface.read_region(crop).chunks_exact(n).map(|px| px.first().copied().unwrap_or(0.0).clamp(0.0, 1.0)).collect()
        } else {
            let surf = l.surface().ok_or_else(|| bad(FILL, "the Generative layer has no pixels"))?;
            let n = surf.channels().max(1);
            surf.read_region(crop).chunks_exact(n).map(|px| px.last().copied().unwrap_or(0.0).clamp(0.0, 1.0)).collect()
        };
        let meta = Meta {
            prompt: prompt.unwrap_or(old.prompt),
            // fork(generative-fill): a new seed unless one is given (the UI always sends the prompt,
            // so keeping the old seed then made Regenerate repeat the same images).
            seed: seed_from(p),
            count: count.unwrap_or(old.count),
            best: best.unwrap_or(old.best),
            crop,
            pick: 0,
            model: model.unwrap_or(old.model),
        };
        return Ok(Plan { doc, crop, coverage, meta, refs, replace: Some(id), anchor: Some(id) });
    }

    let sel = doc.selection.as_ref().ok_or_else(|| bad(FILL, "make a selection first: Generative Fill repaints what is selected"))?;
    let bounds = sel.content_bounds().intersect(&canvas);
    if bounds.is_empty() {
        return Err(bad(FILL, "the selection is empty"));
    }
    let crop = crop_for(bounds, canvas);
    if crop.width() > MAX_CROP_SIDE || crop.height() > MAX_CROP_SIDE {
        return Err(bad(FILL, format!("the selection is too large (at most {MAX_CROP_SIDE} pixels a side with its surroundings)")));
    }
    let n = sel.channels().max(1);
    let coverage: Vec<f32> = sel.read_region(crop).chunks_exact(n).map(|px| px.first().copied().unwrap_or(0.0).clamp(0.0, 1.0)).collect();
    if !coverage.iter().any(|c| *c > 0.02) {
        return Err(bad(FILL, "the selection is empty"));
    }
    let meta = Meta {
        prompt: prompt.unwrap_or_default(),
        seed: seed_from(p),
        count: count.unwrap_or(2),
        best: best.unwrap_or(false),
        crop,
        pick: 0,
        model: model.unwrap_or_else(|| LOCAL.to_string()),
    };
    Ok(Plan { doc, crop, coverage, meta, refs, replace: None, anchor: d.active_layer })
}

/// The document's colours at `rect` as RGB (`0..1` in the document's encoding), with `hide`
/// left out.
pub(crate) fn rgb_of(doc: &Document, hide: Option<LayerId>, rect: Rect) -> Vec<[f32; 3]> {
    rgba_of(doc, hide, rect).into_iter().map(|p| [p[0], p[1], p[2]]).collect()
}

/// [`rgb_of`] with the composite's alpha (fork: transparent canvas must not reach the model as
/// black, see `hr_genfill_prep`).
fn rgba_of(doc: &Document, hide: Option<LayerId>, rect: Rect) -> Vec<[f32; 4]> {
    let mut doc = doc.clone();
    if let Some(id) = hide
        && let Some(l) = doc.layer_mut(id)
    {
        l.visible = false;
    }
    let buf = photocraft_compose::render(&doc, rect);
    let fmt = doc.pixel_format();
    let fmt = PixelFormat::new(fmt.mode, fmt.sample, false);
    let mut enc = [0.0f32; 8];
    buf.px
        .iter()
        .map(|px| {
            from_rgba_into(&fmt, *px, &mut enc);
            [enc[0], enc[1], enc[2], px[3]]
        })
        .collect()
}

/// A layer's own look (as composited alone), scaled so its longer side is at most 1024.
fn reference_of(doc: &Document, id: LayerId) -> Option<(usize, usize, Vec<[f32; 3]>)> {
    let mut solo = doc.clone();
    let keep = id;
    for (path, _, l) in doc.walk() {
        if l.id != keep
            && !doc.layer(keep).is_some_and(|k| k.children().is_some_and(|c| c.iter().any(|x| x.id == l.id)))
            && let Some(m) = solo.layer_at_mut(&path)
        {
            m.visible = false;
        }
    }
    let rect = doc.bounds();
    let (w, h) = (rect.width() as usize, rect.height() as usize);
    let px = rgb_of(&solo, None, rect);
    let scale = (1024.0 / w.max(h).max(1) as f32).min(1.0);
    let (ow, oh) = (((w as f32 * scale) as usize).max(16), ((h as f32 * scale) as usize).max(16));
    Some((ow, oh, resize(&px, w, h, ow, oh)))
}

struct Made {
    mw: usize,
    mh: usize,
    imgs: Vec<Vec<[f32; 3]>>,
}

/// Makes `count` variants of `plan`, the first with the plan's seed plus `seed_offset`.
fn generate_work(plan: &Plan, ctx: &crate::jobs::JobCtx, count: u32, seed_offset: u64) -> Result<Made> {
    let (cw, chh) = (plan.crop.width() as usize, plan.crop.height() as usize);
    ctx.progress(0.02, "Generative Fill");
    let full = rgba_of(&plan.doc, plan.replace, plan.crop);
    let (mw, mh) = model_size(plan.crop.width(), plan.crop.height(), if plan.meta.best { BEST_PX } else { FAST_PX });
    // fork(generative-fill): colour and alpha resized apart, then transparent and selected pixels pre-filled from
    // the photo around them, so the model never sees (and copies) a black frame.
    // Premultiplied while resizing, so empty pixels don't darken the photo's edge.
    let rgb: Vec<[f32; 3]> = full.iter().map(|p| [p[0] * p[3], p[1] * p[3], p[2] * p[3]]).collect();
    let alpha: Vec<[f32; 3]> = full.iter().map(|p| [p[3]; 3]).collect();
    let (rgb, alpha) = (resize(&rgb, cw, chh, mw, mh), resize(&alpha, cw, chh, mw, mh));
    let rgba: Vec<[f32; 4]> = rgb
        .iter()
        .zip(&alpha)
        .map(|(c, a)| {
            let a = a[0];
            if a > 1e-4 { [(c[0] / a).min(1.0), (c[1] / a).min(1.0), (c[2] / a).min(1.0), a] } else { [0.0; 4] }
        })
        .collect();
    let prepared = super::hr_genfill_prep::prepare(mw, mh, &rgba, &hole_of(&plan.coverage, cw, chh, mw, mh));
    let (src, hole) = (prepared.px, prepared.hole);
    let prompt = super::hr_genfill_prep::model_prompt(&plan.meta.prompt, prepared.expand);
    let refs: Vec<(usize, usize, Vec<[f32; 3]>)> = plan.refs.iter().filter_map(|r| reference_of(&plan.doc, *r)).collect();
    ctx.check()?;
    let req = photocraft_ml::GenRequest {
        w: mw,
        h: mh,
        image: &src,
        mask: &hole,
        refs: refs.iter().map(|(w, h, px)| photocraft_ml::Image { w: *w, h: *h, px }).collect(),
        prompt: &prompt,
        seed: plan.meta.seed.wrapping_add(seed_offset),
        count,
        steps: if plan.meta.best { BEST_STEPS } else { FAST_STEPS },
    };
    let cancel = || ctx.cancelled();
    let progress = |f: f32| ctx.progress(0.05 + 0.9 * f, "");
    // fork(generative-fill): a cloud model with the user's own API key, or the local model.
    let made = if plan.meta.model == LOCAL {
        photocraft_ml::generate(&req, &cancel, &progress)
    } else {
        photocraft_ml::cloud_generate(&plan.meta.model, &req, &cancel, &progress)
    };
    let mut imgs = made.map_err(|e| match e {
        photocraft_ml::Error::Off => EngineError::Other("Generative Fill is not available here (AI models are off)".into()),
        photocraft_ml::Error::NotReady => EngineError::Other("the Generative Fill model is not downloaded yet: download it first (about 9 GB)".into()),
        photocraft_ml::Error::Failed(why) if why == "cancelled" => EngineError::Cancelled,
        photocraft_ml::Error::Failed(why) => EngineError::Other(format!("Generative Fill failed: {why}")),
    })?;
    for img in &mut imgs {
        correct_shift(mw, mh, &src, &hole, img);
    }
    Ok(Made { mw, mh, imgs })
}

/// A variant as the layer's pixels over the crop: RGBA, opaque (fork: the layer's mask, made
/// made from the selection, decides what shows).
fn layer_pixels(img: &[[f32; 3]], (mw, mh): (usize, usize), crop: Rect, fmt: &PixelFormat) -> Vec<f32> {
    let (cw, ch) = (crop.width() as usize, crop.height() as usize);
    let up = resize(img, mw, mh, cw, ch);
    let n = fmt.channels();
    let mut out = vec![0.0f32; cw * ch * n];
    for (dst, src) in out.chunks_exact_mut(n).zip(&up) {
        for (d, s) in dst.iter_mut().zip(src) {
            *d = *s;
        }
        if let Some(last) = dst.last_mut() {
            *last = 1.0;
        }
    }
    out
}

/// fork(generative-fill): the Generative layer's Layer Mask (Magnus 2026-12-09): the selection, so the layer keeps
/// the whole generated crop and the mask decides what shows (Feather, Expand and painting stay
/// live in Properties like on any mask). The soft zone and colour matching tried first made
/// results worse and were taken out the same day.
fn soft_mask(plan: &Plan, depth: photocraft_color::SampleType) -> Result<photocraft_doc::LayerMask> {
    let mut surface = photocraft_raster::Surface::with_default(PixelFormat::GRAY8, &[0.0]);
    surface.write_region(plan.crop, &plan.coverage);
    let mask = photocraft_doc::LayerMask { surface, ..photocraft_doc::LayerMask::reveal_all() };
    super::layer_params::mask_at_depth(mask, depth)
}

fn generative_fill(s: &mut Session, p: &Value) -> Result<Value> {
    let plan = plan(s, p)?;
    fill(s, plan, None)
}

/// Starts the job that makes `plan`'s first variant. With `grown` (Generative Expand) the document
/// becomes that one in the same History step, once there is something to put in the new area.
fn fill(s: &mut Session, plan: Plan, grown: Option<Document>) -> Result<Value> {
    let label = if grown.is_some() { EXPAND_HISTORY } else { HISTORY };
    crate::jobs::run(
        s,
        label,
        true,
        move |ctx| {
            // fork(generative-fill): the first variant alone, so it shows as soon as it is ready; the rest follow
            // in their own job (`more`), which Esc can stop without losing what is done.
            let made = generate_work(&plan, ctx, 1, 0)?;
            let first = made.imgs.first().ok_or_else(|| EngineError::Other("the model made no image".into()))?;
            let images = vec![encode_variant(first, made.mw, made.mh)?];
            Ok((plan, made, images))
        },
        move |s, (plan, made, images)| {
            let base = s.active().ok_or(EngineError::NoDocument)?.doc.pixel_format();
            let fmt = PixelFormat::new(base.mode, base.sample, true);
            let count = images.len();
            let variants = HrVariants { seed: plan.meta.seed, images };
            let kept = Some(Arc::new(variants.clone()));
            let mask = soft_mask(&plan, base.sample)?;
            let first = made.imgs.first().ok_or_else(|| EngineError::Other("the model made no image".into()))?;
            let pixels = layer_pixels(first, (made.mw, made.mh), plan.crop, &fmt);
            // `count` stays the number asked for; the variants made so far are in the cache.
            let meta = plan.meta.clone();
            let name = if meta.prompt.trim().is_empty() {
                (if grown.is_some() { "Generative: expand" } else { "Generative: remove" }).to_string()
            } else {
                format!("Generative: {}", meta.prompt.chars().take(40).collect::<String>())
            };
            let crop = plan.crop;
            let replace = plan.replace;
            let anchor = plan.anchor;
            let id = s.edit(label, |doc, active| {
                if let Some(grown) = grown {
                    *doc = grown;
                }
                let id = if let Some(id) = replace {
                    let l = doc.layer_mut(id).ok_or_else(|| EngineError::Other("the Generative layer is gone".into()))?;
                    let surf = crate::pixels_mut(l)?;
                    *surf = photocraft_raster::Surface::new(fmt);
                    surf.write_region(crop, &pixels);
                    l.name = name.clone();
                    l.xmp = Some(Arc::from(meta_xmp(&meta)));
                    l.hr_variants = kept;
                    // A layer from before the soft edge gets its mask now; a mask the user
                    // already has (maybe painted, Feather changed) is kept.
                    if l.mask.is_none() {
                        l.mask = Some(mask.clone());
                    }
                    id
                } else {
                    let mut l = Layer::raster(name.clone(), fmt);
                    crate::pixels_mut(&mut l)?.write_region(crop, &pixels);
                    l.xmp = Some(Arc::from(meta_xmp(&meta)));
                    l.hr_variants = kept;
                    l.mask = Some(mask.clone());
                    crate::layer_place::insert_new(doc, anchor, l, crate::layer_place::Place::Above)
                };
                *active = Some(id);
                Ok(id)
            })?;
            s.hint_damage(crop);
            cache_put(id, variants);
            let doc_id = s.active().map(|d| d.doc.id);
            if let Some(doc_id) = doc_id
                && meta.count as usize > count
            {
                more::queue(doc_id, id, meta.seed, meta.count, plan.refs.clone());
            }
            Ok(json!({"layer": id.0, "variants": count, "wanted": meta.count, "seed": meta.seed, "damage": [crop.x0, crop.y0, crop.x1, crop.y1]}))
        },
    )
}

fn generative_variant(s: &mut Session, p: &Value) -> Result<Value> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let id = match p.get("layer").filter(|v| !v.is_null()) {
        Some(v) => LayerId(v.as_u64().ok_or_else(|| bad(VARIANT, "`layer` must be a layer id"))?),
        None => d.active_layer.ok_or_else(|| bad(VARIANT, "no active layer"))?,
    };
    let k = p.get("index").and_then(Value::as_u64).ok_or_else(|| bad(VARIANT, "`index` (from 0) is required"))? as usize;
    let l = d.doc.layer(id).ok_or_else(|| bad(VARIANT, format!("no layer {}", id.0)))?;
    let mut meta = meta_of(l).ok_or_else(|| bad(VARIANT, "that layer is not a Generative layer"))?;
    let v =
        variants_of(l).ok_or_else(|| bad(VARIANT, "this layer was saved without its variants: regenerate to make new ones"))?;
    let count = v.images.len();
    let png = v.images.get(k).ok_or_else(|| bad(VARIANT, format!("there are {count} variants (index 0 to {})", count.saturating_sub(1))))?;
    let base = d.doc.pixel_format();
    let fmt = PixelFormat::new(base.mode, base.sample, true);
    let crop = meta.crop;
    let (img, mw, mh) = decode_variant(png).ok_or_else(|| bad(VARIANT, "that variant can't be read"))?;
    let pixels = layer_pixels(&img, (mw, mh), crop, &fmt);
    meta.pick = k;
    s.edit("Generative Fill Variant", |doc, _| {
        let l = doc.layer_mut(id).ok_or_else(|| EngineError::Other("the Generative layer is gone".into()))?;
        let surf = crate::pixels_mut(l)?;
        *surf = photocraft_raster::Surface::new(fmt);
        surf.write_region(crop, &pixels);
        l.xmp = Some(Arc::from(meta_xmp(&meta)));
        l.hr_variants = Some(Arc::new(v));
        Ok(())
    })?;
    s.hint_damage(crop);
    Ok(json!({"layer": id.0, "index": k, "variants": count}))
}

fn generative_setup(_s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("download").and_then(Value::as_bool) == Some(true) {
        photocraft_ml::gen_download();
    }
    let mut v = setup_json(photocraft_ml::gen_setup());
    v["cloud"] = cloud_models();
    Ok(v)
}

/// A downloaded model's state as a setup command answers it (AI Upscale's too).
pub(crate) fn setup_json(state: photocraft_ml::GenSetup) -> Value {
    match state {
        photocraft_ml::GenSetup::Missing { bytes } => json!({"state": "missing", "bytes": bytes}),
        photocraft_ml::GenSetup::Downloading { done, total, file } => json!({"state": "downloading", "done": done, "total": total, "file": file}),
        photocraft_ml::GenSetup::Ready => json!({"state": "ready"}),
        photocraft_ml::GenSetup::Failed(why) => json!({"state": "failed", "error": why}),
    }
}

/// fork(generative-fill): the cloud models and whether each has a key (never the key itself).
fn cloud_models() -> Value {
    Value::Array(photocraft_ml::CLOUD_PROVIDERS.iter().map(|(id, name)| json!({"id": id, "name": name, "hasKey": photocraft_ml::cloud_has_key(id)})).collect())
}

/// fork(generative-fill): saves or forgets a cloud model's API key (on this computer only; not journaled).
fn generative_cloud_key(_s: &mut Session, p: &Value) -> Result<Value> {
    let provider = p.get("provider").and_then(Value::as_str).ok_or_else(|| bad(CLOUD_KEY, "`provider` is required"))?;
    let key = match p.get("key") {
        None | Some(Value::Null) => "",
        Some(Value::String(k)) => k.as_str(),
        Some(_) => return Err(bad(CLOUD_KEY, "`key` must be a string")),
    };
    if provider != "geminiModel" && !photocraft_ml::CLOUD_PROVIDERS.iter().any(|(id, _)| *id == provider) {
        return Err(bad(CLOUD_KEY, format!("unknown cloud model \"{provider}\"")));
    }
    photocraft_ml::cloud_set_key(provider, key).map_err(|e| bad(CLOUD_KEY, e))?;
    Ok(json!({"provider": provider, "hasKey": photocraft_ml::cloud_has_key(provider), "cloud": cloud_models()}))
}

/// fork(generative-fill): Generative Expand: the canvas grows by `left`/`top`/`right`/`bottom` pixels and
/// Generative Fill paints the new area (and a soft band just inside the old edge, so no seam
/// shows) into a Generative layer. Both are one History step, made when the fill is ready: until
/// then, and when it fails or is cancelled, the document stays as it was.
fn generative_expand(s: &mut Session, p: &Value) -> Result<Value> {
    let side = |k: &str| -> Result<u32> {
        match p.get(k) {
            None | Some(Value::Null) => Ok(0),
            Some(v) => v.as_u64().filter(|n| *n <= 8192).map(|n| n as u32).ok_or_else(|| bad(EXPAND, format!("`{k}` must be 0 to 8192 pixels"))),
        }
    };
    let (l, t, r, b) = (side("left")?, side("top")?, side("right")?, side("bottom")?);
    if l + t + r + b == 0 {
        return Err(bad(EXPAND, "give how far to expand: left, top, right and/or bottom (pixels)"));
    }
    let overlap = match p.get("overlap") {
        None | Some(Value::Null) => 16,
        Some(v) => v.as_u64().filter(|n| *n <= 256).ok_or_else(|| bad(EXPAND, "`overlap` must be 0 to 256 pixels"))? as i32,
    };
    // Check the fill's own params before anything changes.
    let model = model_param(EXPAND, p)?.unwrap_or_else(|| LOCAL.to_string());
    // fork(generative-fill): and that the model can run, so a missing model or key never leaves a grown,
    // empty canvas to undo (feature review 2026-12-12 #12).
    if let Some(why) = model_unavailable(&model) {
        return Err(EngineError::Other(why));
    }
    let mut params = p.clone();
    if let Some(o) = params.as_object_mut() {
        o.remove("layer");
    }
    // The canvas grows in a scratch session.
    let (doc, active) = s.active().map(|d| ((*d.doc).clone(), d.active_layer)).ok_or(EngineError::NoDocument)?;
    let id = doc.id;
    let mut scratch = Session::new();
    scratch.add_document(doc, None);
    if let Some(d) = scratch.active_mut() {
        d.active_layer = active;
    }
    let canvas = expand_canvas(&mut scratch, (l, t, r, b), overlap)?;
    let plan = plan(&scratch, &params)?;
    let mut grown = (*plan.doc).clone();
    grown.id = id;
    let mut out = fill(s, plan, Some(grown))?;
    out["canvas"] = json!([canvas.width(), canvas.height()]);
    Ok(out)
}

/// fork(generative-fill): why `model` can't make images right now (`None`: it can).
fn model_unavailable(model: &str) -> Option<String> {
    if !photocraft_ml::enabled() {
        return Some("Generative Fill is not available here (AI models are off)".into());
    }
    if model != LOCAL {
        let name = photocraft_ml::CLOUD_PROVIDERS.iter().find(|(id, _)| *id == model).map_or(model, |(_, n)| *n);
        return (!photocraft_ml::cloud_has_key(model)).then(|| format!("{name} needs an API key: add it with Add API key next to the model menu"));
    }
    match photocraft_ml::gen_setup() {
        photocraft_ml::GenSetup::Ready => None,
        photocraft_ml::GenSetup::Missing { .. } => Some("the Generative Fill model is not downloaded yet: download it first (about 9 GB)".into()),
        photocraft_ml::GenSetup::Downloading { .. } => Some("the Generative Fill model is still downloading".into()),
        photocraft_ml::GenSetup::Failed(why) => Some(format!("the Generative Fill model could not be downloaded ({why})")),
    }
}

/// Grows the canvas by (`left`, `top`, `right`, `bottom`) and selects the new area plus a soft band
/// `overlap` wide inside the old edges. Returns the new canvas.
fn expand_canvas(s: &mut Session, (l, t, r, b): (u32, u32, u32, u32), overlap: i32) -> Result<Rect> {
    let d = s.active().ok_or(EngineError::NoDocument)?;
    if d.doc.pixel_format().mode != ColorMode::Rgb {
        return Err(bad(EXPAND, "Generative Expand needs an RGB document (Image › Mode › RGB Color)"));
    }
    let old = d.doc.bounds();
    let (nw, nh) = (u64::from(old.width()) + u64::from(l + r), u64::from(old.height()) + u64::from(t + b));
    if nw > 30_000 || nh > 30_000 {
        return Err(bad(EXPAND, "the expanded canvas would be too large"));
    }
    if r + b > 0 {
        s.execute("image.canvasSize", json!({"width": r, "height": b, "relative": true, "anchor": "topLeft", "extensionColor": "transparent"}))?;
    }
    if l + t > 0 {
        s.execute("image.canvasSize", json!({"width": l, "height": t, "relative": true, "anchor": "bottomRight", "extensionColor": "transparent"}))?;
    }
    let canvas = s.active().ok_or(EngineError::NoDocument)?.doc.bounds();
    // The old image now starts at (l, t). Keep a band `overlap` wide inside its new edges only.
    let inset = |grew: u32| if grew > 0 { overlap } else { 0 };
    let keep = Rect::new(
        i32::try_from(l).unwrap_or(0) + inset(l),
        i32::try_from(t).unwrap_or(0) + inset(t),
        i32::try_from(l).unwrap_or(0) + i32::try_from(old.width()).unwrap_or(0) - inset(r),
        i32::try_from(t).unwrap_or(0) + i32::try_from(old.height()).unwrap_or(0) - inset(b),
    );
    s.execute("select.rect", json!({"x": canvas.x0, "y": canvas.y0, "width": canvas.width(), "height": canvas.height()}))?;
    if keep.width() > 0 && keep.height() > 0 {
        let feather = (overlap / 2).max(0);
        s.execute("select.rect", json!({"x": keep.x0, "y": keep.y0, "width": keep.width(), "height": keep.height(), "mode": "subtract", "feather": feather}))?;
    }
    Ok(canvas)
}

#[path = "hr_genfill_more.rs"]
mod more;
pub use more::{making, take_queued};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: MORE,
            label: "Generative Fill More Variants",
            menu: &[],
            shortcut: None,
            params: r#"{"layer":layerId (a Generative layer made in this session)} → {layer,variants} (a background job: makes the variants the layer still lacks, one at a time; each shows as soon as it is ready, and cancelling keeps those made)"#,
            enabled: has_doc,
            run: more::generative_more,
            journal: false,
        },
        CommandSpec {
            id: FILL,
            label: "Generative Fill…",
            menu: &[],
            shortcut: None,
            params: r#"{"prompt":string="" (empty = remove what is selected),"variants":1..8=2,"quality":"fast"|"best"="fast","model":"local"|"flux-fill"|"nano-banana"="local" (fork: cloud models need an API key, image.generativeCloudKey),"seed":int?,"references":[layerId]? (up to 9 layers whose look guides the result),"layer":layerId? (regenerate that Generative layer; prompt, quality and variants default to its own, a new seed unless "seed" is given)} → {layer,variants,seed,damage} (a background job; needs the model: image.generativeSetup)"#,
            enabled: has_doc,
            run: generative_fill,
            journal: true,
        },
        CommandSpec {
            id: VARIANT,
            label: "Generative Fill Variant",
            menu: &[],
            shortcut: None,
            params: r#"{"index":int (from 0),"layer":layerId? (default: the active layer)} → {layer,index,variants}"#,
            enabled: has_doc,
            run: generative_variant,
            journal: true,
        },
        CommandSpec {
            id: EXPAND,
            label: "Generative Expand…",
            menu: &[],
            shortcut: None,
            params: r#"{"left":0..8192=0,"top":0..8192=0,"right":0..8192=0,"bottom":0..8192=256 (pixels to add on each side),"prompt":string="" (empty = continue the picture),"variants":1..8=2,"quality":"fast"|"best"="fast","model":"local"|"flux-fill"|"nano-banana"="local","overlap":0..256=16 (a soft band inside the old edge that is repainted too, so no seam shows)} → {layer,variants,seed,damage,canvas} (the canvas grows, then a Generative Fill job)"#,
            enabled: has_doc,
            run: generative_expand,
            journal: true,
        },
        CommandSpec {
            id: CLOUD_KEY,
            label: "Cloud Model API Key",
            menu: &[],
            shortcut: None,
            params: r#"{"provider":"flux-fill"|"nano-banana"|"geminiModel" (the Gemini image model id to use),"key":string (empty forgets it)} → {provider,hasKey,cloud} (saved on this computer only)"#,
            enabled: |_| Ok(()),
            run: generative_cloud_key,
            journal: false,
        },
        CommandSpec {
            id: SETUP,
            label: "Generative Fill Setup",
            menu: &[],
            shortcut: None,
            params: r#"{"download":bool=false (start the one-time download, about 9 GB)} → {state:"missing"|"downloading"|"ready"|"failed",bytes?,done?,total?,file?,error?}"#,
            enabled: |_| Ok(()),
            run: generative_setup,
            journal: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_survives_the_xmp_packet() {
        let m = Meta {
            prompt: "a \"red\" <bike> & a\nlamp".into(),
            seed: 42,
            count: 4,
            best: true,
            crop: Rect::new(1, 2, 300, 400),
            pick: 2,
            model: "flux-fill".into(),
        };
        let mut l = Layer::raster("g", PixelFormat::RGBA8);
        l.xmp = Some(Arc::from(meta_xmp(&m)));
        assert_eq!(meta_of(&l), Some(m));
        l.xmp = Some(Arc::from("<x:xmpmeta/>"));
        assert!(!is_generative(&l));
    }

    /// The variants were gone once the app closed.
    #[test]
    fn variants_are_kept_in_the_layer() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 40, "height": 40, "background": "transparent"})).unwrap();
        let crop = Rect::new(4, 4, 36, 36);
        let m = Meta { prompt: "x".into(), seed: 7, count: 2, best: false, crop, pick: 0, model: LOCAL.into() };
        let png = |c: [f32; 3]| encode_variant(&[c; 16 * 16], 16, 16).unwrap();
        let id = s
            .edit("fill", |doc, active| {
                let mut l = Layer::raster("Generative: x", PixelFormat::RGBA8);
                l.xmp = Some(Arc::from(meta_xmp(&m)));
                l.hr_variants = Some(Arc::new(HrVariants { seed: 7, images: vec![png([1.0, 0.0, 0.0])] }));
                *active = Some(l.id);
                let id = l.id;
                doc.layers.push(l);
                Ok(id)
            })
            .unwrap();
        // The second one arrives from its job.
        cache_put(id, HrVariants { seed: 7, images: vec![png([1.0, 0.0, 0.0])] });
        cache_append(id, 7, png([0.0, 1.0, 0.0])).unwrap();
        assert!(cache_append(id, 8, png([0.0; 3])).is_none(), "another run");
        keep_variants(&mut s);
        assert_eq!(s.active().unwrap().doc.layer(id).unwrap().hr_variants.as_ref().unwrap().images.len(), 2);
        // A copy of the document in a new session: nothing in memory, both still there.
        VARIANTS.lock().unwrap().retain(|x| x.0 != id);
        assert_eq!(generative_info(s.active().unwrap().doc.layer(id).unwrap()).unwrap()["cached"], 2);
        s.execute(VARIANT, json!({"index": 1})).unwrap();
        let l = s.active().unwrap().doc.layer(id).unwrap().clone();
        assert_eq!(l.source_surface().unwrap().pixel(20, 20), [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(l.duplicate().hr_variants, l.hr_variants);
        assert!(s.execute(VARIANT, json!({"index": 2})).is_err());
    }

    #[test]
    fn model_size_is_about_a_megapixel_in_steps_of_16() {
        let (w, h) = model_size(4000, 3000, FAST_PX);
        assert!(w % 16 == 0 && h % 16 == 0 && w > h);
        assert!(((w * h) as f64 - FAST_PX).abs() / FAST_PX < 0.1);
        let (w, h) = model_size(100, 100, FAST_PX);
        assert!(w >= 256 && h >= 256);
    }

    #[test]
    fn the_hole_reaches_every_selected_pixel_and_a_little_more() {
        let (w, h) = (100, 100);
        let cov: Vec<f32> = (0..w * h).map(|i| if (40..60).contains(&(i % w)) && (40..60).contains(&(i / w)) { 1.0 } else { 0.0 }).collect();
        let hole = hole_of(&cov, w, h, 50, 50);
        assert!(hole[25 * 50 + 25] && hole[19 * 50 + 19], "inside and just outside");
        assert!(!hole[5 * 50 + 5], "far away stays");
    }

    #[test]
    fn colour_drift_is_taken_out() {
        let (w, h) = (20, 20);
        let src = vec![[0.5f32; 3]; w * h];
        let hole: Vec<bool> = (0..w * h).map(|i| (8..12).contains(&(i % w)) && (8..12).contains(&(i / w))).collect();
        let mut img = vec![[0.6f32; 3]; w * h];
        correct_shift(w, h, &src, &hole, &mut img);
        assert!((img[10 * w + 10][0] - 0.5).abs() < 1e-5);
    }

    #[test]
    fn bad_params_are_errors_not_crashes() {
        let mut s = Session::new();
        assert!(s.execute(FILL, json!({})).is_err(), "no document");
        s.execute("file.new", json!({"width": 64, "height": 64})).unwrap();
        assert!(s.execute(FILL, json!({"prompt": "x"})).is_err(), "no selection");
        s.execute("select.rect", json!({"x": 10, "y": 10, "width": 20, "height": 20})).unwrap();
        for p in [
            json!({"prompt": 3}),
            json!({"variants": 0}),
            json!({"variants": 99}),
            json!({"quality": "max"}),
            json!({"references": [999]}),
            json!({"layer": 999}),
        ] {
            assert!(s.execute(FILL, p.clone()).is_err(), "{p}");
        }
        assert!(s.execute(VARIANT, json!({"index": 0})).is_err(), "not a Generative layer");
        assert!(s.execute(VARIANT, json!({})).is_err());
        assert!(s.execute(SETUP, json!({})).is_ok());
        assert!(s.execute(FILL, json!({"model": "dall-e"})).is_err());
        assert!(s.execute(CLOUD_KEY, json!({"provider": "nope", "key": "x"})).is_err());
        assert!(s.execute(CLOUD_KEY, json!({})).is_err());
    }

    #[test]
    fn expand_grows_the_canvas_and_selects_the_new_area() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 100, "height": 80, "background": "white"})).unwrap();
        assert!(s.execute(EXPAND, json!({})).is_err(), "nothing to expand");
        assert!(s.execute(EXPAND, json!({"left": -5})).is_err());
        assert!(s.execute(EXPAND, json!({"right": 99999})).is_err());
        // Tests never switch the AI models on: Expand refuses before the canvas changes.
        assert!(s.execute(EXPAND, json!({"left": 20, "bottom": 30, "prompt": "sky"})).is_err());
        let b = s.active().unwrap().doc.bounds();
        assert_eq!((b.width(), b.height()), (100, 80), "no grown, empty canvas to undo");
        assert!(s.execute(EXPAND, json!({"left": 20, "model": "flux-fill"})).is_err(), "no API key");
        assert_eq!(s.active().unwrap().doc.bounds().width(), 100);
        // A run that fails (here: no model) leaves the document and its History alone.
        let states = s.active().unwrap().history.entries().len();
        let mut scratch = Session::new();
        scratch.add_document((*s.active().unwrap().doc).clone(), None);
        expand_canvas(&mut scratch, (20, 0, 0, 30), 16).unwrap();
        let p = plan(&scratch, &json!({})).unwrap();
        let grown = (*p.doc).clone();
        assert!(fill(&mut s, p, Some(grown)).is_err());
        assert_eq!(s.active().unwrap().doc.bounds().width(), 100);
        assert_eq!(s.active().unwrap().history.entries().len(), states);
        // The canvas part on its own.
        expand_canvas(&mut s, (20, 0, 0, 30), 16).unwrap();
        let d = s.active().unwrap();
        assert_eq!((d.doc.bounds().width(), d.doc.bounds().height()), (120, 110));
        let sel = d.doc.selection.as_ref().expect("the new area is selected");
        let at = |x: i32, y: i32| sel.read_region(Rect::new(x, y, x + 1, y + 1)).first().copied().unwrap_or(0.0);
        assert!(at(5, 40) > 0.9, "new left strip");
        assert!(at(60, 100) > 0.9, "new bottom strip");
        assert!(at(70, 30) < 0.1, "the old middle stays");
    }
}
