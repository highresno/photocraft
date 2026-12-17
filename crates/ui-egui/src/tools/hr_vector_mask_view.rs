//! fork(masks): while a vector mask or a layer (pixel) mask is selected, the part of the layer the mask
//! hides shows tinted, in the overlay colour and opacity every mask shares (red at 50 % by
//! default; Properties of any mask, UPSTREAM.md › One mask system). Both kinds use this one
//! view, so they look the same. Display only: the canvas shows
//! a copy of the document with a tinted, unmasked duplicate of the layer under it; the document,
//! export and the composite never see it (UPSTREAM.md › Vector-style path tools).

use photocraft_color::{BlendMode, Color};
use photocraft_doc::{Document, Effect, Effects, Fill, FxCommon, Layer, LayerContent, LayerId};

use crate::PhotocraftApp;

/// Key bit of this preview in the canvas display chain (others use bits 37–50 and 63).
const KEY: u64 = 1 << 52;

/// What to show: the layer whose vector mask is edited and the tint over its hidden part.
pub(crate) struct Ghost {
    pub key: u64,
    layer: LayerId,
    /// The selected mask is the pixel layer mask, not the vector mask.
    pixel: bool,
    tint: Color,
    strength: f32,
}

/// The ghost to show, when the active document's vector mask is selected.
pub(crate) fn ghost(app: &PhotocraftApp, idx: usize, doc: &Document, revision: u64) -> Option<Ghost> {
    if app.session.active_index() != Some(idx) {
        return None;
    }
    // A mask shown on its own (⌥-click) or as the ⇧⌥ rubylith draws itself over the canvas: no
    // tinted copy under it, which would tint twice and make each brush step redraw the whole view.
    if app.session.documents().get(idx).is_some_and(|st| st.channel_view.layer_mask.is_some()) {
        return None;
    }
    // fork(masks): a selected vector mask shows its overlay with any tool, in the colour and opacity
    // every mask shares (UPSTREAM.md › One mask system).
    let o = &app.session.prefs().layer_mask_overlay;
    if !o.show {
        return None;
    }
    let [r, g, b] = o.rgb();
    let (tint, strength) = (Color::rgba(r, g, b, 1.0), o.alpha());
    let (id, pixel) = match crate::vector_ui::targeted_vector_mask(app) {
        Some((id, _)) => (id, false),
        None => (pixel_target(app)?, true),
    };
    let layer = doc.layer(LayerId(id))?;
    // A clipped pixel layer's hidden part is clipped again by the base: show it as it is.
    // Layers without pixels of their own (adjustment, group) get a canvas-wide
    // tint instead, which follows the clip like the layer does. A pixel mask on those keeps the
    // rubylith over the canvas (`hr_mask_overlay`), which shows the same thing.
    if (layer.clipped && !covers_canvas(layer)) || !layer.visible {
        return None;
    }
    if pixel && (covers_canvas(layer) || !layer.mask.as_ref().is_some_and(|m| m.enabled)) {
        return None;
    }
    // The tint is part of the key, so a colour or strength change rebuilds the preview.
    let look = tint.to_rgba8().iter().fold(u64::from(strength.to_bits()), |h, &c| h.rotate_left(8) ^ u64::from(c));
    let mix = revision.wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ id.wrapping_mul(0xff51_afd7_ed55_8ccd)
        ^ u64::from(pixel) << 7
        ^ look.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    Some(Ghost { key: KEY | (mix & (KEY - 1)), layer: LayerId(id), pixel, tint, strength })
}

/// The active layer when the Layers panel targets its pixel layer mask.
fn pixel_target(app: &PhotocraftApp) -> Option<u64> {
    let st = app.session.active()?;
    let layer = st.active_layer.and_then(|id| st.doc.layer(id))?;
    matches!(crate::panels::hr_mask_props::targeted(app, layer)?, crate::hr_mask_kit::MaskRef::Layer).then_some(layer.id.0)
}

/// Whether a selected pixel layer mask on `layer` shows through this view (pixels drawn tinted
/// under the layer) rather than the rubylith over the canvas.
pub(crate) fn shows_pixel_mask(layer: &Layer) -> bool {
    !layer.clipped && !covers_canvas(layer)
}

/// Layers whose effect reaches the whole canvas (or artboard) rather than pixels of their own:
/// their hidden part is everything outside the mask.
fn covers_canvas(layer: &Layer) -> bool {
    // fork(live-effects): an Adjustment Layer too: a copy of it without its mask drew the whole
    // adjusted picture under it, so the mask looked as if it did nothing and no tint showed
    // (UPSTREAM.md › Adjustment Layers replace what is below).
    matches!(layer.content, LayerContent::Adjustment(_) | LayerContent::Group(_)) || photocraft_doc::hr_effect_layer::is_effect_layer(layer)
}

impl Ghost {
    /// A copy of `doc` with the hidden part of the layer tinted: a tinted, unmasked duplicate of
    /// the layer under it, or, for a layer without pixels of its own, a tint layer above it
    /// masked by the inverse of its vector mask.
    pub(crate) fn build(&self, doc: &Document) -> Option<Document> {
        let layer = doc.layer(self.layer)?;
        if !self.pixel && covers_canvas(layer) {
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
        // One id for the ghost of this layer, so the GPU keeps its textures between rebuilds
        // (every brush step on the mask rebuilds it) instead of uploading the layer again.
        ghost.id = LayerId(self.layer.0 ^ (1 << 61));
        // Only the selected mask is lifted; the other one still limits the ghost.
        if self.pixel {
            ghost.mask = None;
        } else {
            ghost.vector_mask = None;
        }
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
