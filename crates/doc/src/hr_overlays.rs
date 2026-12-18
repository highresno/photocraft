//! fork(guides-fields-text): the canvas overlays a document shows when Grid is on (Magnus 2026-12-18;
//! UPSTREAM.md › Grid overlays). Composition guides, a divided grid, an aspect-ratio frame with the
//! outside dimmed, title/action safe zones, social-media UI zones and a template image. They are a
//! view aid: saved with the document, never in its pixels, its exports or its history (undo keeps
//! the overlays as they are, and changing them does not make the document unsaved).
//!
//! Everything here is plain data in fractions of the frame it is drawn in, so the UI maps it onto
//! any artboard. Values from a file or a command are hostile: [`Overlays::sanitized`] clamps them.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Most composition guides kept at once (there are fewer kinds; this bounds a hostile file).
pub const MAX_PICKS: usize = 16;
/// Divided grid: fewest and most columns or rows.
pub const DIVISIONS: [u8; 2] = [2, 24];
/// Largest template image kept (bytes of the encoded file).
pub const MAX_IMAGE_BYTES: usize = 32 << 20;

/// Which grid shows under the overlays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GridMode {
    /// Preferences › Guides, Grid & Slices (a line every so many units), as Grid always drew.
    #[default]
    Spacing,
    /// `columns` × `rows` equal cells, whatever the size.
    Divided,
    Off,
}

/// Title/action safe percentages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SafeStandard {
    /// Action 90 %, title 80 % (After Effects, Final Cut, cameras).
    #[default]
    Classic,
    /// EBU R 95: action 93 % (3.5 % margin), graphics 90 % (5 % margin).
    Ebu,
    /// `action_pct` and `title_pct`.
    Custom,
}

impl SafeStandard {
    /// (action, title) in percent of the frame's width and height.
    pub fn percents(self, custom: [f32; 2]) -> [f32; 2] {
        match self {
            Self::Classic => [90.0, 80.0],
            Self::Ebu => [93.0, 90.0],
            Self::Custom => custom,
        }
    }
}

/// A social platform whose buttons and captions cover a vertical video.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Social {
    TikTok,
    Reels,
    Shorts,
}

impl Social {
    pub const ALL: [Social; 3] = [Self::TikTok, Self::Reels, Self::Shorts];

    pub fn label(self) -> &'static str {
        match self {
            Self::TikTok => "TikTok",
            Self::Reels => "Instagram Reels",
            Self::Shorts => "YouTube Shorts",
        }
    }

    /// Approximate covered margins in percent of a 9:16 frame: [top, right, bottom, left]. No
    /// platform publishes these; they are third-party measurements at 1080 × 1920 (AdaptlyPost,
    /// December 2026), so the popout marks them as approximate and lets them be adjusted.
    pub fn margins(self) -> [f32; 4] {
        match self {
            Self::TikTok => [5.6, 11.1, 16.7, 5.6],
            Self::Reels => [10.9, 7.8, 16.1, 0.0],
            Self::Shorts => [6.3, 8.9, 15.6, 0.0],
        }
    }
}

/// One composition guide: its id (the Crop tool's overlay ids, `thirds`, `goldenSpiral`, …) and
/// orientation. Unknown ids are kept, so a file from a newer build loses nothing, and not drawn.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Pick {
    pub id: String,
    pub orient: u8,
}

/// A template image laid over the frame (a platform's UI mock-up, a logo position).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlayImage {
    /// The file's name, for the popout.
    pub name: String,
    /// 0–1.
    pub opacity: f32,
    /// The encoded file as picked (PNG, JPEG, …). Saved as its own blob in the native file.
    #[serde(skip)]
    pub bytes: Arc<Vec<u8>>,
}

impl Default for OverlayImage {
    fn default() -> Self {
        OverlayImage { name: String::new(), opacity: 0.5, bytes: Arc::new(Vec::new()) }
    }
}

/// A document's overlays. The default is what Grid drew before overlays existed: the grid alone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Overlays {
    pub grid: GridMode,
    pub columns: u8,
    pub rows: u8,
    pub composition: Vec<Pick>,
    /// Aspect-ratio frame (width, height), centred and as large as fits; `None` = the whole board.
    pub frame: Option<[f32; 2]>,
    /// How dark the area outside the frame is, 0–0.95.
    pub dim: f32,
    pub action_safe: bool,
    pub title_safe: bool,
    pub safe_standard: SafeStandard,
    /// Custom (action, title) percent.
    pub safe_custom: [f32; 2],
    pub social: Option<Social>,
    /// The social zone's [top, right, bottom, left] margins in percent (from [`Social::margins`],
    /// then as adjusted).
    pub social_margins: [f32; 4],
    /// Line colours as `[r, g, b]`: composition guides and the divided grid, safe and social
    /// zones, the frame.
    pub composition_color: [u8; 3],
    pub safe_color: [u8; 3],
    pub frame_color: [u8; 3],
    /// Line opacity, 0.1–1.
    pub opacity: f32,
    pub dashed: bool,
    pub image: Option<OverlayImage>,
}

impl Default for Overlays {
    fn default() -> Self {
        Overlays {
            grid: GridMode::Spacing,
            columns: 4,
            rows: 4,
            composition: Vec::new(),
            frame: None,
            dim: 0.6,
            action_safe: false,
            title_safe: false,
            safe_standard: SafeStandard::Classic,
            safe_custom: [90.0, 80.0],
            social: None,
            social_margins: [0.0; 4],
            composition_color: [79, 195, 247],
            safe_color: [255, 213, 79],
            frame_color: [255, 255, 255],
            opacity: 0.8,
            dashed: false,
            image: None,
        }
    }
}

fn fin(v: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if v.is_finite() { v.clamp(lo, hi) } else { default }
}

impl Overlays {
    /// Whether nothing but the plain grid is set (the file then stores nothing).
    pub fn is_default(&self) -> bool {
        *self == Overlays::default()
    }

    /// The composition guide `id`, if on.
    pub fn pick(&self, id: &str) -> Option<&Pick> {
        self.composition.iter().find(|p| p.id == id)
    }

    /// Turns composition guide `id` on or off (`None` toggles). Returns whether it is now on.
    pub fn set_pick(&mut self, id: &str, on: Option<bool>) -> bool {
        let has = self.pick(id).is_some();
        let want = on.unwrap_or(!has);
        if want && !has && self.composition.len() < MAX_PICKS {
            self.composition.push(Pick { id: id.to_string(), orient: 0 });
        } else if !want {
            self.composition.retain(|p| p.id != id);
        }
        self.pick(id).is_some()
    }

    /// (action, title) safe percent in use.
    pub fn safe_percents(&self) -> [f32; 2] {
        self.safe_standard.percents(self.safe_custom)
    }

    /// The same overlays with every number in range, at most [`MAX_PICKS`] guides (no duplicate
    /// ids) and an image only when it has bytes within [`MAX_IMAGE_BYTES`].
    pub fn sanitized(mut self) -> Self {
        let d = Overlays::default();
        self.columns = self.columns.clamp(DIVISIONS[0], DIVISIONS[1]);
        self.rows = self.rows.clamp(DIVISIONS[0], DIVISIONS[1]);
        let mut seen = Vec::new();
        self.composition.retain(|p| {
            let keep = !p.id.is_empty() && p.id.len() <= 64 && !seen.contains(&p.id);
            if keep {
                seen.push(p.id.clone());
            }
            keep
        });
        self.composition.truncate(MAX_PICKS);
        for p in &mut self.composition {
            p.orient %= 4;
        }
        self.frame = self.frame.filter(|[w, h]| w.is_finite() && h.is_finite() && *w > 0.0 && *h > 0.0 && w / h > 0.05 && w / h < 20.0);
        self.dim = fin(self.dim, 0.0, 0.95, d.dim);
        self.safe_custom = [fin(self.safe_custom[0], 10.0, 100.0, 90.0), fin(self.safe_custom[1], 10.0, 100.0, 80.0)];
        for m in &mut self.social_margins {
            *m = fin(*m, 0.0, 45.0, 0.0);
        }
        self.opacity = fin(self.opacity, 0.1, 1.0, d.opacity);
        self.image = self.image.filter(|i| !i.bytes.is_empty() && i.bytes.len() <= MAX_IMAGE_BYTES).map(|mut i| {
            i.opacity = fin(i.opacity, 0.0, 1.0, 0.5);
            i.name.truncate(255);
            i
        });
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_values_come_back_in_range() {
        let o = Overlays {
            columns: 0,
            rows: 200,
            dim: f32::NAN,
            opacity: 9.0,
            frame: Some([f32::INFINITY, 1.0]),
            social_margins: [-5.0, 90.0, f32::NAN, 10.0],
            composition: vec![Pick { id: "thirds".into(), orient: 7 }, Pick { id: "thirds".into(), orient: 0 }, Pick { id: String::new(), orient: 0 }],
            image: Some(OverlayImage { bytes: Arc::new(Vec::new()), ..OverlayImage::default() }),
            ..Overlays::default()
        }
        .sanitized();
        assert!(o.columns >= DIVISIONS[0] && o.rows <= DIVISIONS[1]);
        assert!(o.dim.is_finite() && o.opacity <= 1.0 && o.frame.is_none() && o.image.is_none());
        assert!(o.social_margins.iter().all(|m| (0.0..=45.0).contains(m)));
        assert_eq!(o.composition.len(), 1);
        assert!(o.composition[0].orient < 4);
    }

    #[test]
    fn toggling_a_guide_adds_and_removes_it() {
        let mut o = Overlays::default();
        assert!(o.set_pick("thirds", None));
        assert!(!o.set_pick("thirds", None));
        assert!(o.is_default());
    }
}
