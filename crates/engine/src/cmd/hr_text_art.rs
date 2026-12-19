//! fork(pixel-effects): Text Art's characters from a real font (UPSTREAM.md › Camera and retro effects). The
//! engine renders each character of the chosen set once with the type engine into a small glyph
//! atlas, sorted sparse to dense by ink, and hands it to the effect ([`settings`]). Dither's old
//! ASCII style opens as Text Art ([`adopt`]).

use std::sync::{Arc, Mutex, PoisonError};

use photocraft_algo::hr_looks::text_art::{self, Atlas, Colors, GlyphSet, Kind};
use photocraft_doc::{Document, SmartFilter};
use serde_json::{Map, Value, json};

/// The atlas's glyph height in pixels (the effect scales it to the cell).
const GLYPH_PX: u32 = 40;
/// Most characters one set holds.
const MAX_CHARS: usize = 256;
/// Monospace families tried first, in order; else the type engine's default.
const MONO: [&str; 6] = ["Consolas", "Cascadia Mono", "Menlo", "DejaVu Sans Mono", "Liberation Mono", "Courier New"];

fn f(p: &Value, k: &str, d: f32) -> f32 {
    p.get(k).and_then(Value::as_f64).map_or(d, |v| v as f32)
}

/// `[r, g, b]` (0–1) of a `#rrggbb` field.
fn hex(p: &Value, k: &str, d: [f32; 3]) -> [f32; 3] {
    match p.get(k).and_then(Value::as_str) {
        Some(h) if h.len() == 7 && h.starts_with('#') => {
            let ch = |j: usize| h.get(j..j + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).map_or(0.0, |v| f32::from(v) / 255.0);
            [ch(1), ch(3), ch(5)]
        }
        _ => d,
    }
}

/// Text Art's settings from its params, with the glyph atlas for its characters.
pub(crate) fn settings(p: &Value, time: f32) -> text_art::Settings {
    let d = text_art::Settings::default();
    let kind = match p.get("type").and_then(Value::as_str) {
        Some("codeRain") => Kind::CodeRain,
        Some("blocks") => Kind::Blocks,
        Some("custom") => Kind::Custom,
        _ => Kind::Ascii,
    };
    let chars: String = match kind {
        Kind::CodeRain => text_art::CODE_RAIN.into(),
        // fork(pixel-effects): ASCII uses the characters typed in its Characters field too, when there
        // are any (Magnus 2026-12-19, UPSTREAM.md › Light effects review).
        Kind::Custom | Kind::Ascii => {
            let own: String = p.get("characters").and_then(Value::as_str).unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
            // A space always gives the darkest cells somewhere to go.
            if own.trim().is_empty() { text_art::ASCII.into() } else { format!(" {own}") }
        }
        _ => text_art::ASCII.into(),
    };
    text_art::Settings {
        kind,
        cell_size: f(p, "cellSize", d.cell_size),
        colors: match p.get("colors").and_then(Value::as_str) {
            Some("oneColor") => Colors::OneColor,
            Some("green") => Colors::Green,
            _ => Colors::Original,
        },
        color: hex(p, "color", d.color),
        background: hex(p, "background", d.background),
        brightness: f(p, "brightness", 0.0),
        contrast: f(p, "contrast", 0.0),
        invert: p.get("invert").and_then(Value::as_bool).unwrap_or(false),
        trails: f(p, "trails", d.trails),
        seed: f(p, "seed", d.seed),
        time,
        atlas: if kind == Kind::Blocks { Atlas::default() } else { atlas(&chars) },
    }
}

/// The atlas for `chars`, kept between runs (a handful of sets at most).
///
/// fork(pixel-effects): the cache is never locked while a set renders, and a set renders on its own
/// thread ([`build`]): effects render on rayon threads, and the type engine's rasterizer is
/// parallel too, so a render waiting there could pick up another tile of this effect on the same
/// thread and lock the cache again (a hang, Magnus 2026-12-19: Text Art froze on Preset › Default).
fn atlas(chars: &str) -> Atlas {
    static CACHE: Mutex<Vec<(String, Arc<GlyphSet>)>> = Mutex::new(Vec::new());
    let cached = |chars: &str| CACHE.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|(k, _)| k == chars).map(|(_, a)| a.clone());
    if let Some(a) = cached(chars) {
        return Atlas(Some(a));
    }
    let Some(set) = build(chars) else { return Atlas::default() };
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    // Another tile may have built the same set meanwhile: keep one.
    if let Some((_, a)) = cache.iter().find(|(k, _)| k == chars) {
        return Atlas(Some(a.clone()));
    }
    let set = Arc::new(set);
    if cache.len() >= 8 {
        cache.remove(0);
    }
    cache.push((chars.to_string(), set.clone()));
    Atlas(Some(set))
}

/// [`render`] on a one-thread pool of its own, so the type engine's parallel work never runs
/// other jobs of the caller's pool on the caller's thread while the type engine is locked.
fn build(chars: &str) -> Option<GlyphSet> {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    let pool = POOL.get_or_init(|| rayon::ThreadPoolBuilder::new().num_threads(1).thread_name(|_| "photo-text-art".into()).build().ok());
    match pool {
        Some(p) => p.install(|| render(chars)),
        None => render(chars),
    }
}

/// Every character of `chars` rendered in a monospace font, cropped to a character cell
/// (0.6 of its height wide). `None` while the fonts are still loading or none could be read.
fn render(chars: &str) -> Option<GlyphSet> {
    let engine = photocraft_text::try_shared()?;
    let mut e = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let family = MONO.iter().find(|f| e.has_family(f)).map_or_else(String::new, |f| (*f).to_string());
    let style = photocraft_doc::text::CharStyle { font_family: family, weight: 400, ..Default::default() };
    let (w, h) = (((GLYPH_PX as f32) * 0.6).round() as usize, GLYPH_PX as usize);
    let x0 = (GLYPH_PX as usize).saturating_sub(w) / 2;
    let mut seen: Vec<char> = Vec::new();
    let mut glyphs: Vec<(char, Vec<u8>)> = Vec::new();
    for c in chars.chars() {
        if seen.contains(&c) || seen.len() >= MAX_CHARS {
            continue;
        }
        seen.push(c);
        let (px, bytes) = photocraft_text::glyphs::preview(&mut *e, &style, c, GLYPH_PX);
        let px = px as usize;
        let mut cell = vec![0u8; w * h];
        for y in 0..h.min(px) {
            for x in 0..w {
                if let (Some(v), Some(o)) = (bytes.get(y * px + x0 + x), cell.get_mut(y * w + x)) {
                    *o = *v;
                }
            }
        }
        // A character the font can't draw comes out empty: leave it out (the space stays).
        if c == ' ' || cell.iter().any(|v| *v > 0) {
            glyphs.push((c, cell));
        }
    }
    (glyphs.len() > 1).then(|| GlyphSet { w, h, glyphs: text_art::sort_by_ink(glyphs) })
}

/// Dither's old ASCII style as a Text Art stage: same cell height, tones and colours.
fn convert(f: &mut SmartFilter) -> bool {
    if f.command != crate::hr_looks_cmds::DITHER || f.params.get("style").and_then(Value::as_str) != Some("ascii") {
        return false;
    }
    let old = f.params.as_object().cloned().unwrap_or_default();
    let mut p: Map<String, Value> = old.iter().filter(|(k, _)| k.starts_with("__")).map(|(k, v)| (k.clone(), v.clone())).collect();
    let get = |k: &str| old.get(k).cloned();
    p.insert("type".into(), json!("ascii"));
    p.insert("cellSize".into(), get("cellSize").unwrap_or(json!(8.0)));
    for k in ["brightness", "contrast"] {
        if let Some(v) = get(k) {
            p.insert(k.into(), v);
        }
    }
    match old.get("colors").and_then(Value::as_str) {
        Some("original") => {
            p.insert("colors".into(), json!("original"));
        }
        Some("twoColors") => {
            p.insert("colors".into(), json!("oneColor"));
            p.insert("color".into(), get("light").unwrap_or(json!("#ffffff")));
            p.insert("background".into(), get("dark").unwrap_or(json!("#000000")));
        }
        _ => {
            p.insert("colors".into(), json!("oneColor"));
            p.insert("color".into(), json!("#ffffff"));
            p.insert("background".into(), json!("#000000"));
        }
    }
    f.command = crate::hr_looks_cmds::TEXT_ART.into();
    f.params = Value::Object(p);
    true
}

/// Dither stages with the old ASCII style in an opened document become Text Art.
pub fn adopt(doc: &mut Document) {
    crate::cmd::hr_blur::adopt_with(doc, convert);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Many tiles of one Text Art on rayon threads, its glyphs not built yet: every tile gets the
    /// set and none hangs (the cache was locked while the type engine rasterized in parallel).
    #[test]
    fn tiles_on_rayon_threads_share_one_new_atlas_without_hanging() {
        use rayon::prelude::*;
        // The fonts are read (the app has them once its font scan is done).
        let _ = photocraft_text::shared();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let n: usize = (0..64usize)
                .into_par_iter()
                .map(|i| {
                    let p = json!({"type": "custom", "characters": format!("aZ#@%{}", i % 3)});
                    usize::from(settings(&p, 0.0).atlas.0.is_some())
                })
                .sum();
            let _ = tx.send(n);
        });
        let n = rx.recv_timeout(std::time::Duration::from_secs(120)).expect("Text Art's glyphs hung");
        assert_eq!(n, 64);
    }

    #[test]
    fn dither_ascii_becomes_text_art_and_keeps_its_id() {
        let mut f = SmartFilter {
            command: crate::hr_looks_cmds::DITHER.into(),
            params: json!({"style": "ascii", "cellSize": 10, "colors": "twoColors", "dark": "#102030", "light": "#f0e0d0", "__hrId": 7}),
            blend: photocraft_doc::BlendMode::Normal,
            opacity: 1.0,
            visible: true,
        };
        assert!(convert(&mut f));
        assert_eq!(f.command, crate::hr_looks_cmds::TEXT_ART);
        assert_eq!(f.params["__hrId"], 7);
        assert_eq!(f.params["background"], "#102030");
        let mut other = SmartFilter { command: crate::hr_looks_cmds::DITHER.into(), params: json!({"style": "bayer4"}), ..f.clone() };
        assert!(!convert(&mut other), "other Dither styles stay");
    }
}
