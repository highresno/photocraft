//! fork: while a path tool edits a vector mask, the part of the layer the mask hides shows
//! tinted (white at 65 % by default; colour and strength in Properties › Vector Mask, red or off in Preferences › General). Display only: the canvas shows
//! a copy of the document with a tinted, unmasked duplicate of the layer under it; the document,
//! export and the composite never see it (UPSTREAM.md › Vector-style path tools).

use photocraft_color::{BlendMode, Color};
use photocraft_doc::{Document, Effect, Effects, Fill, FxCommon, Layer, LayerContent, LayerId};
use photocraft_engine::prefs::VectorMaskEditOverlay;

use crate::PhotocraftApp;
use crate::state::Tool;

/// Key bit of this preview in the canvas display chain (others use bits 37–50 and 63).
const KEY: u64 = 1 << 52;

/// What to show: the layer whose vector mask is edited and the tint over its hidden part.
pub(crate) struct Ghost {
    pub key: u64,
    layer: LayerId,
    tint: Color,
    strength: f32,
}

/// The ghost to show, when the active document's targeted vector mask is being edited with a
/// path tool.
pub(crate) fn ghost(app: &PhotocraftApp, idx: usize, doc: &Document, revision: u64) -> Option<Ghost> {
    if app.session.active_index() != Some(idx) {
        return None;
    }
    let path_tool = matches!(
        app.ui.tool,
        Tool::Pen
            | Tool::FreeformPen
            | Tool::CurvaturePen
            | Tool::PathSelection
            | Tool::DirectSelection
            | Tool::AddAnchorPoint
            | Tool::DeleteAnchorPoint
            | Tool::ConvertPoint
    );
    let overlay = app.session.prefs().general.vector_mask_edit_overlay;
    let (tint, strength) = match overlay {
        VectorMaskEditOverlay::Off => return None,
        VectorMaskEditOverlay::White => {
            let ([r, g, b], strength) = overlay_color(&app.session.prefs().general);
            (Color::rgba(r, g, b, 1.0), strength)
        }
        VectorMaskEditOverlay::Red => (Color::rgba(1.0, 0.0, 0.0, 1.0), 0.5),
    };
    if !path_tool {
        return None;
    }
    let (id, _) = crate::vector_ui::targeted_vector_mask(app)?;
    let layer = doc.layer(LayerId(id))?;
    // A clipped pixel layer's hidden part is clipped again by the base: show it as it is.
    // Layers without pixels of their own (adjustment, group, Vector layer) get a canvas-wide
    // tint instead, which follows the clip like the layer does.
    if (layer.clipped && !covers_canvas(&layer.content)) || !layer.visible {
        return None;
    }
    // The tint is part of the key, so a colour or strength change rebuilds the preview.
    let look = tint.to_rgba8().iter().fold(u64::from(strength.to_bits()), |h, &c| h.rotate_left(8) ^ u64::from(c));
    let mix = revision.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ id.wrapping_mul(0xff51_afd7_ed55_8ccd) ^ overlay as u64 ^ look.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    Some(Ghost { key: KEY | (mix & (KEY - 1)), layer: LayerId(id), tint, strength })
}

/// The tint's colour (0..1 RGB) and strength (0..1) from Preferences › General, which
/// Properties › Vector Mask edits; white at 65 % for a value that isn't one.
pub(crate) fn overlay_color(g: &photocraft_engine::prefs::General) -> ([f32; 3], f32) {
    let rgb = photocraft_engine::prefs::parse_hex(&g.vector_mask_overlay_color).unwrap_or([255, 255, 255]).map(|v| f32::from(v) / 255.0);
    let o = g.vector_mask_overlay_opacity;
    (rgb, if o.is_finite() { o.clamp(0.0, 100.0) / 100.0 } else { 0.65 })
}

/// Layers whose effect reaches the whole canvas (or artboard) rather than pixels of their own:
/// their hidden part is everything outside the mask.
fn covers_canvas(content: &LayerContent) -> bool {
    matches!(content, LayerContent::Adjustment(_) | LayerContent::Group(_))
}

impl Ghost {
    /// A copy of `doc` with the hidden part of the layer tinted: a tinted, unmasked duplicate of
    /// the layer under it, or, for a layer without pixels of its own, a tint layer above it
    /// masked by the inverse of its vector mask.
    pub(crate) fn build(&self, doc: &Document) -> Option<Document> {
        let layer = doc.layer(self.layer)?;
        if covers_canvas(&layer.content) {
            let mut mask = layer.vector_mask.clone()?;
            mask.path.inverted = !mask.path.inverted;
            // The hidden side grows where the mask's own Expand shrinks it.
            mask.expand = -mask.expand;
            mask.density = 1.0;
            mask.enabled = true;
            let mut tint = Layer::new("Vector mask overlay", LayerContent::Fill(Fill::Solid(self.tint)));
            tint.opacity = self.strength;
            tint.vector_mask = Some(mask);
            tint.clipped = layer.clipped;
            let mut shown = doc.clone();
            shown.insert_above(Some(self.layer), tint);
            return Some(shown);
        }
        let mut ghost = layer.duplicate();
        ghost.vector_mask = None;
        ghost.clipped = false;
        ghost.blend = BlendMode::Normal;
        ghost.fill_opacity = 1.0;
        ghost.link_group = None;
        ghost.effects = Effects {
            enabled: true,
            items: vec![Effect::ColorOverlay { common: FxCommon::new(BlendMode::Normal, self.strength), color: self.tint }],
            psd_raw: None,
            reference: None,
            live: None,
            stage_masks: Vec::new(),
        };
        let mut shown = doc.clone();
        shown.insert_below(Some(self.layer), ghost);
        Some(shown)
    }
}
