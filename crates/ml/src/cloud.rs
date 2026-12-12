//! fork(generative-fill): cloud image models with the user's own API key (Generative Fill's Cloud models, the
//! Remove tool's Cloud AI).
//!
//! - **FLUX Fill** (Black Forest Labs, `flux-pro-1.0-fill`): a true inpainting model; takes the
//!   image and a black-and-white mask (white = repaint). Key: `BFL_API_KEY` or the saved key.
//! - **Nano Banana** (Google Gemini image models, `gemini-3.1-flash-image` by default): an
//!   instruction editor; it gets the image, the area marked in a second image and the prompt, and
//!   the caller keeps only the selected area of its answer. Key: `GEMINI_API_KEY` or the saved key.
//!
//! Keys are saved in `cloud-keys.json` next to the models folder, only on this computer, and are
//! never written to logs or results. Nothing is sent anywhere unless a caller asks for a cloud
//! model by name.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};

use crate::native::{lock, models_dir};
use crate::enabled;
use crate::{Error, GenRequest, Image};

const BFL_FILL: &str = "https://api.bfl.ai/v1/flux-pro-1.0-fill";
const GEMINI: &str = "https://generativelanguage.googleapis.com/v1beta/models";
/// Nano Banana 2 (Gemini 3.1 Flash Image); the saved settings may name another Gemini image model.
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.1-flash-image";
/// The longest a cloud request may take before it is given up.
const TIMEOUT: Duration = Duration::from_secs(240);
/// Largest answer read (a 2K PNG in base64 is about 10 MB).
const MAX_BODY: u64 = 96 << 20;

use crate::CLOUD_PROVIDERS as PROVIDERS;

static KEYS: std::sync::Mutex<Option<BTreeMap<String, String>>> = std::sync::Mutex::new(None);

fn keys_file() -> Option<PathBuf> {
    let dir = models_dir()?;
    Some(dir.parent().map_or_else(|| dir.join("cloud-keys.json"), |p| p.join("cloud-keys.json")))
}

fn load() -> BTreeMap<String, String> {
    let mut g = lock(&KEYS);
    if let Some(k) = g.as_ref() {
        return k.clone();
    }
    let k: BTreeMap<String, String> =
        keys_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    *g = Some(k.clone());
    k
}

fn env_key(provider: &str) -> Option<String> {
    let var = match provider {
        "flux-fill" => "BFL_API_KEY",
        "nano-banana" => "GEMINI_API_KEY",
        _ => return None,
    };
    std::env::var(var).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn key(provider: &str) -> Option<String> {
    load().get(provider).cloned().filter(|k| !k.is_empty()).or_else(|| env_key(provider))
}

/// Saves (or, with an empty `key`, forgets) the API key for `provider`.
pub fn set_key(provider: &str, key: &str) -> Result<(), String> {
    if !PROVIDERS.iter().any(|(id, _)| *id == provider) && provider != "geminiModel" {
        return Err(format!("unknown cloud model \"{provider}\""));
    }
    let mut keys = load();
    let key = key.trim();
    if key.is_empty() {
        keys.remove(provider);
    } else {
        keys.insert(provider.to_string(), key.chars().take(500).collect());
    }
    let file = keys_file().ok_or("no settings folder")?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&keys).map_err(|e| e.to_string())?;
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    *lock(&KEYS) = Some(keys);
    Ok(())
}

/// Whether `provider` has a key (saved or in the environment).
pub fn has_key(provider: &str) -> bool {
    key(provider).is_some()
}

/// The cloud model the Remove tool uses: FLUX Fill when it has a key (a real inpainting model),
/// else Nano Banana.
pub fn default_provider() -> Option<&'static str> {
    PROVIDERS.iter().map(|(id, _)| *id).find(|id| has_key(id))
}

// ---------------------------------------------------------------------------------------------
// Pixels in and out

fn png_rgb(w: usize, h: usize, px: &[[f32; 3]]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(|e| Error::Failed(e.to_string()))?;
        let data: Vec<u8> = px.iter().take(w * h).flat_map(|p| p.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)).collect();
        wr.write_image_data(&data).map_err(|e| Error::Failed(e.to_string()))?;
    }
    Ok(out)
}

fn png_mask(w: usize, h: usize, hole: &[bool]) -> Result<Vec<u8>, Error> {
    let px: Vec<[f32; 3]> = hole.iter().take(w * h).map(|m| if *m { [1.0; 3] } else { [0.0; 3] }).collect();
    png_rgb(w, h, &px)
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Decodes an answer image and stretches it to `w × h`.
fn decode(bytes: &[u8], w: usize, h: usize) -> Result<Vec<[f32; 3]>, Error> {
    let img = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| Error::Failed(e.to_string()))?
        .decode()
        .map_err(|e| Error::Failed(format!("the answer is not an image: {e}")))?
        .to_rgb8();
    let (iw, ih) = (img.width() as usize, img.height() as usize);
    let px: Vec<[f32; 3]> = img.pixels().map(|p| p.0.map(|v| f32::from(v) / 255.0)).collect();
    Ok(if (iw, ih) == (w, h) { px } else { crate::prep::resize_rgb(&px, iw, ih, w, h) })
}

fn post(url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Value, Error> {
    let mut req = ureq::post(url).config().http_status_as_error(false).timeout_global(Some(TIMEOUT)).build();
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut resp =
        req.header("Content-Type", "application/json").header("User-Agent", "Photocraft-dev").send(body.to_string()).map_err(|e| Error::Failed(e.to_string()))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().with_config().limit(MAX_BODY).read_to_string().map_err(|e| Error::Failed(e.to_string()))?;
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::String(text.chars().take(300).collect()));
    if status >= 400 {
        return Err(Error::Failed(format!("the cloud model answered {status}: {}", short_error(&v))));
    }
    Ok(v)
}

fn get(url: &str, headers: &[(&str, &str)]) -> Result<Vec<u8>, Error> {
    let mut req = ureq::get(url).config().http_status_as_error(false).timeout_global(Some(TIMEOUT)).build();
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut resp = req.header("User-Agent", "Photocraft-dev").call().map_err(|e| Error::Failed(e.to_string()))?;
    let status = resp.status().as_u16();
    let bytes = resp.body_mut().with_config().limit(MAX_BODY).read_to_vec().map_err(|e| Error::Failed(e.to_string()))?;
    if status >= 400 {
        return Err(Error::Failed(format!("the cloud model answered {status}")));
    }
    Ok(bytes)
}

/// The useful part of an error answer (never the request, which holds no key anyway).
fn short_error(v: &Value) -> String {
    let msg = v
        .pointer("/error/message")
        .or_else(|| v.pointer("/detail/0/msg"))
        .or_else(|| v.get("detail"))
        .or_else(|| v.get("message"))
        .map_or_else(|| v.to_string(), |m| m.as_str().map_or_else(|| m.to_string(), str::to_string));
    msg.chars().take(300).collect()
}

// ---------------------------------------------------------------------------------------------
// FLUX Fill

fn flux_fill(key: &str, req: &GenRequest<'_>, seed: u64, cancel: &dyn Fn() -> bool) -> Result<Vec<[f32; 3]>, Error> {
    let (w, h, image, mask, prompt) = (req.w, req.h, req.image, req.mask, req.prompt);
    let body = json!({
        "image": b64(&png_rgb(w, h, image)?),
        "mask": b64(&png_mask(w, h, mask)?),
        "prompt": prompt,
        "seed": seed & 0x7fff_ffff,
        "steps": 50,
        "output_format": "png",
        "safety_tolerance": 2,
    });
    let headers = [("x-key", key), ("accept", "application/json")];
    let job = post(BFL_FILL, &headers, &body)?;
    let poll = job.get("polling_url").and_then(Value::as_str).ok_or_else(|| Error::Failed(format!("no job from FLUX Fill: {}", short_error(&job))))?.to_string();
    let start = Instant::now();
    loop {
        if cancel() {
            return Err(Error::Failed("cancelled".into()));
        }
        if start.elapsed() > TIMEOUT {
            return Err(Error::Failed("FLUX Fill took too long".into()));
        }
        std::thread::sleep(Duration::from_millis(700));
        let bytes = get(&poll, &headers)?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|e| Error::Failed(e.to_string()))?;
        match v.get("status").and_then(Value::as_str).unwrap_or("") {
            "Ready" => {
                let url = v.pointer("/result/sample").and_then(Value::as_str).ok_or_else(|| Error::Failed("FLUX Fill gave no image".into()))?;
                return decode(&get(url, &[])?, w, h);
            }
            "Pending" | "Queued" | "Processing" | "" => {}
            s if s.contains("Moderated") => return Err(Error::Failed("FLUX Fill refused the request (content moderation)".into())),
            s => return Err(Error::Failed(format!("FLUX Fill: {s}"))),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Nano Banana (Gemini)

/// The first image anywhere in a Gemini answer (`inlineData` or `inline_data`, base64).
fn find_image(v: &Value) -> Option<String> {
    match v {
        Value::Object(m) => {
            for k in ["inlineData", "inline_data"] {
                if let Some(d) = m.get(k)
                    && d.get("mimeType").or_else(|| d.get("mime_type")).and_then(Value::as_str).is_some_and(|t| t.starts_with("image/"))
                    && let Some(data) = d.get("data").and_then(Value::as_str)
                {
                    return Some(data.to_string());
                }
            }
            m.values().find_map(find_image)
        }
        Value::Array(a) => a.iter().find_map(find_image),
        _ => None,
    }
}

fn aspect(w: usize, h: usize) -> &'static str {
    if w == 0 || h == 0 {
        return "1:1";
    }
    let r = w as f64 / h.max(1) as f64;
    let opts = [("1:1", 1.0), ("4:3", 4.0 / 3.0), ("3:4", 0.75), ("3:2", 1.5), ("2:3", 2.0 / 3.0), ("16:9", 16.0 / 9.0), ("9:16", 9.0 / 16.0), ("21:9", 21.0 / 9.0)];
    opts.iter().min_by(|a, b| (a.1 - r).abs().total_cmp(&(b.1 - r).abs())).map_or("1:1", |o| o.0)
}

fn nano_banana(key: &str, req: &GenRequest<'_>, seed: u64) -> Result<Vec<[f32; 3]>, Error> {
    let (w, h, image, mask, prompt, refs) = (req.w, req.h, req.image, req.mask, req.prompt, &req.refs);
    let model = load().get("geminiModel").cloned().filter(|m| !m.trim().is_empty()).unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string());
    let task = if prompt.trim().is_empty() {
        "Remove what is inside the white area of the mask and fill it so it matches its surroundings seamlessly, as if it had never been there.".to_string()
    } else {
        format!("In the white area of the mask, add: {prompt}. Blend it in naturally with matching light, perspective and grain.")
    };
    let text = format!(
        "You are editing the first image. The second image is a mask: change only the pixels under its white area and keep everything else exactly as it is, at the same framing and size. {task} Answer with the edited image only."
    );
    let mut parts = vec![
        json!({"text": text}),
        json!({"inline_data": {"mime_type": "image/png", "data": b64(&png_rgb(w, h, image)?)}}),
        json!({"inline_data": {"mime_type": "image/png", "data": b64(&png_mask(w, h, mask)?)}}),
    ];
    for r in refs.iter().take(6) {
        parts.push(json!({"text": "Reference for the look of what to add:"}));
        parts.push(json!({"inline_data": {"mime_type": "image/png", "data": b64(&png_rgb(r.w, r.h, r.px)?)}}));
    }
    let body = json!({
        "contents": [{"role": "user", "parts": parts}],
        "generationConfig": {"responseModalities": ["IMAGE"], "seed": seed & 0x7fff_ffff, "imageConfig": {"aspectRatio": aspect(w, h)}},
    });
    let url = format!("{GEMINI}/{model}:generateContent");
    let v = post(&url, &[("x-goog-api-key", key)], &body)?;
    let data = find_image(&v).ok_or_else(|| {
        let why = v.pointer("/candidates/0/finishReason").and_then(Value::as_str).or_else(|| v.pointer("/promptFeedback/blockReason").and_then(Value::as_str)).unwrap_or("no image in the answer");
        Error::Failed(format!("Nano Banana: {why}"))
    })?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| Error::Failed(e.to_string()))?;
    decode(&bytes, w, h)
}

// ---------------------------------------------------------------------------------------------
// Entry points

fn ready(provider: &str) -> Result<String, Error> {
    if !enabled() {
        return Err(Error::Off);
    }
    if !PROVIDERS.iter().any(|(id, _)| *id == provider) {
        return Err(Error::Failed(format!("unknown cloud model \"{provider}\"")));
    }
    key(provider).ok_or_else(|| Error::Failed(format!("{provider} needs an API key (Add API key next to the model menu)")))
}

/// Generative Fill with a cloud model: `req.count` images (one request each, seeds counting up).
pub fn generate(provider: &str, req: &GenRequest<'_>, cancel: &dyn Fn() -> bool, progress: &dyn Fn(f32)) -> Result<Vec<Vec<[f32; 3]>>, Error> {
    let key = ready(provider)?;
    let n = req.w.checked_mul(req.h).ok_or_else(|| Error::Failed("image too large".into()))?;
    if n == 0 || req.image.len() < n || req.mask.len() < n {
        return Err(Error::Failed("image and mask sizes don't match".into()));
    }
    let count = req.count.clamp(1, 8) as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        if cancel() {
            return Err(Error::Failed("cancelled".into()));
        }
        progress(i as f32 / count as f32);
        let seed = req.seed.wrapping_add(i as u64);
        let img = match provider {
            "flux-fill" => flux_fill(&key, req, seed, cancel)?,
            _ => nano_banana(&key, req, seed)?,
        };
        out.push(img);
    }
    progress(1.0);
    Ok(out)
}

/// The Remove tool's Cloud AI: `img` with `hole` filled by the default cloud model, at `img`'s size.
pub fn inpaint(img: Image<'_>, hole: &[bool]) -> Result<Vec<[f32; 3]>, Error> {
    if !enabled() {
        return Err(Error::Off);
    }
    let provider = default_provider().ok_or_else(|| Error::Failed("Cloud AI needs an API key for FLUX Fill or Nano Banana".into()))?;
    let n = img.w.checked_mul(img.h).ok_or_else(|| Error::Failed("image too large".into()))?;
    if n == 0 || img.px.len() < n || hole.len() < n {
        return Err(Error::Failed("image and hole sizes don't match".into()));
    }
    // About a megapixel, sides a multiple of 16.
    let scale = (1_000_000.0 / n as f64).sqrt().min(1.0);
    let snap = |v: usize| (((v as f64 * scale / 16.0).round() as usize) * 16).max(64);
    let (mw, mh) = (snap(img.w), snap(img.h));
    let px = crate::prep::resize_rgb(img.px, img.w, img.h, mw, mh);
    let mut mask = vec![false; mw * mh];
    for y in 0..img.h {
        for x in 0..img.w {
            if hole.get(y * img.w + x).copied().unwrap_or(false)
                && let Some(m) = mask.get_mut((y * mh / img.h).min(mh - 1) * mw + (x * mw / img.w).min(mw - 1))
            {
                *m = true;
            }
        }
    }
    let req = GenRequest { w: mw, h: mh, image: &px, mask: &mask, refs: Vec::new(), prompt: "", seed: 1, count: 1, steps: 0 };
    let mut imgs = generate(provider, &req, &|| false, &|_| {})?;
    let first = imgs.pop().ok_or_else(|| Error::Failed("the cloud model made no image".into()))?;
    Ok(crate::prep::resize_rgb(&first, mw, mh, img.w, img.h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_image_in_either_spelling_and_picks_aspects() {
        let v = json!({"candidates": [{"content": {"parts": [{"text": "x"}, {"inlineData": {"mimeType": "image/png", "data": "QUJD"}}]}}]});
        assert_eq!(find_image(&v).as_deref(), Some("QUJD"));
        let v = json!({"x": [{"inline_data": {"mime_type": "image/jpeg", "data": "Zg=="}}]});
        assert_eq!(find_image(&v).as_deref(), Some("Zg=="));
        assert_eq!(find_image(&json!({"inlineData": {"mimeType": "text/plain", "data": "x"}})), None);
        assert_eq!(aspect(1600, 900), "16:9");
        assert_eq!(aspect(500, 500), "1:1");
        assert_eq!(aspect(0, 0), "1:1");
    }

    #[test]
    fn png_round_trip_and_off_without_enable() {
        let px = vec![[1.0, 0.5, 0.0]; 6];
        let png = png_rgb(3, 2, &px).unwrap();
        let back = decode(&png, 3, 2).unwrap();
        assert!((back[0][1] - 0.5).abs() < 0.01);
        assert!(decode(b"not an image", 3, 2).is_err());
        let img = Image { w: 3, h: 2, px: &px };
        assert_eq!(inpaint(img, &[true; 6]), Err(Error::Off));
        assert!(set_key("nope", "x").is_err());
    }
}
