//! fork(live-effects): Auto Tone, Auto Contrast and Auto Color (UPSTREAM.md › Adjustments are live
//! effects). They are no longer Image menu commands of their own but the Auto button of the Levels
//! and Curves effects; this is their one implementation (0.1 % clipping, Photoshop's defaults),
//! from three 256-bin histograms (red, green, blue).

use photocraft_doc::adjust::LevelsChannel;
use serde_json::{Value, json};

/// The three Auto kinds: (key, label).
pub const KINDS: [(&str, &str); 3] = [("tone", "Auto Tone"), ("contrast", "Auto Contrast"), ("color", "Auto Color")];

/// Black and white points with `clip` (fraction) clipped at each end.
fn clip_points(h: &[u64; 256], clip: f64) -> (f32, f32) {
    let total: u64 = h.iter().sum();
    if total == 0 {
        return (0.0, 1.0);
    }
    let lim = (total as f64 * clip) as u64;
    let (mut acc, mut lo) = (0u64, 0usize);
    while lo < 254 && acc + h.get(lo).copied().unwrap_or(0) <= lim {
        acc += h.get(lo).copied().unwrap_or(0);
        lo += 1;
    }
    let (mut acc, mut hi) = (0u64, 255usize);
    while hi > lo + 1 && acc + h.get(hi).copied().unwrap_or(0) <= lim {
        acc += h.get(hi).copied().unwrap_or(0);
        hi -= 1;
    }
    (lo as f32 / 255.0, hi as f32 / 255.0)
}

fn median(h: &[u64; 256]) -> f32 {
    let total: u64 = h.iter().sum();
    let mut acc = 0;
    for (i, v) in h.iter().enumerate() {
        acc += v;
        if acc * 2 >= total {
            return i as f32 / 255.0;
        }
    }
    0.5
}

/// The per-channel (red, green, blue) Levels that Auto `kind` ("tone", "contrast" or "color")
/// finds in histograms `h`.
pub fn per_channel(kind: &str, h: &[[u64; 256]; 3]) -> [LevelsChannel; 3] {
    let clip = 0.001;
    let mut per = [LevelsChannel::default(), LevelsChannel::default(), LevelsChannel::default()];
    if kind == "contrast" {
        // Same points for all channels (preserves colour), from the combined histogram.
        let mut all = [0u64; 256];
        for c in h {
            for (a, v) in all.iter_mut().zip(c) {
                *a += v;
            }
        }
        let (lo, hi) = clip_points(&all, clip);
        for p in &mut per {
            (p.in_black, p.in_white) = (lo, hi);
        }
        return per;
    }
    for (p, hc) in per.iter_mut().zip(h) {
        (p.in_black, p.in_white) = clip_points(hc, clip);
    }
    if kind == "color" {
        // Neutralise midtones: move each channel's median onto the average median.
        let meds: Vec<f32> = h.iter().map(median).collect();
        let target = meds.iter().sum::<f32>() / 3.0;
        for (p, med) in per.iter_mut().zip(&meds) {
            let t = ((med - p.in_black) / (p.in_white - p.in_black).max(1e-3)).clamp(0.02, 0.98);
            let want = ((target - p.in_black) / (p.in_white - p.in_black).max(1e-3)).clamp(0.02, 0.98);
            // out = t^(1/g) = want  →  g = ln t / ln want
            p.gamma = (t.ln() / want.ln()).clamp(0.1, 9.99);
        }
    }
    per
}

/// 8-bit histograms from an editor's 32-bit ones.
pub fn widen(h: [&[u32; 256]; 3]) -> [[u64; 256]; 3] {
    h.map(|c| c.map(u64::from))
}

/// The Levels params ("red", "green", "blue"; master left as it is) Auto `kind` sets.
pub fn levels_params(kind: &str, h: &[[u64; 256]; 3]) -> Value {
    let per = per_channel(kind, h);
    let ch = |p: &LevelsChannel| json!({"inBlack": (p.in_black * 255.0).round(), "inWhite": (p.in_white * 255.0).round(), "gamma": p.gamma, "outBlack": 0, "outWhite": 255});
    json!({"red": ch(&per[0]), "green": ch(&per[1]), "blue": ch(&per[2])})
}

/// The Curves points ("red", "green", "blue") Auto `kind` sets: each channel's black and white
/// points, and its midtone where Auto Color moves it.
pub fn curves_params(kind: &str, h: &[[u64; 256]; 3]) -> Value {
    let per = per_channel(kind, h);
    let curve = |p: &LevelsChannel| {
        let (b, w) = (p.in_black * 255.0, p.in_white * 255.0);
        let mut pts = vec![json!([b.round(), 0.0])];
        if (p.gamma - 1.0).abs() > 1e-3 {
            let x = b + (w - b) * 0.5;
            pts.push(json!([x.round(), (255.0 * 0.5f32.powf(1.0 / p.gamma)).round()]));
        }
        pts.push(json!([w.round(), 255.0]));
        Value::Array(pts)
    };
    json!({"red": curve(&per[0]), "green": curve(&per[1]), "blue": curve(&per[2])})
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A histogram with every pixel between `lo` and `hi`.
    fn band(lo: usize, hi: usize) -> [u64; 256] {
        let mut h = [0u64; 256];
        for v in h.iter_mut().take(hi + 1).skip(lo) {
            *v = 100;
        }
        h
    }

    #[test]
    fn auto_tone_stretches_each_channel_to_its_own_range() {
        let h = [band(40, 200), band(60, 180), band(20, 220)];
        let per = per_channel("tone", &h);
        assert!(per[0].in_black > 0.1 && per[0].in_white < 0.9, "red range found");
        assert!(per[1].in_black > per[0].in_black, "green starts later than red");
        let c = per_channel("contrast", &h);
        assert!(c.iter().all(|p| p.in_black == c[0].in_black && p.in_white == c[0].in_white), "contrast keeps colour");
    }
}
