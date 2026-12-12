//! fork(masks): the overlay a selected pixel mask shows where it hides (UPSTREAM.md › One mask
//! system). It reuses the layer mask rubylith (`\`, ⇧⌥-click) as a display-only view: nothing is
//! stored in the document's channel view, so painting, pasting and the menus behave as with the
//! overlay off. Colour, opacity and on/off are one preference for every mask
//! (`layerMaskOverlay`). A selected vector mask, and a layer mask on a layer with pixels of its
//! own, show through `hr_vector_mask_view` instead: hidden pixels drawn tinted under the layer.

use photocraft_engine::channel_cmds::ChannelTarget;
use photocraft_engine::mask_view_cmds::{LayerMaskView, MaskViewMode};

use crate::PhotocraftApp;
use crate::hr_mask_kit::MaskRef;

/// The overlay view for the active document's selected pixel mask, when the overlay is on.
pub(crate) fn auto_view(app: &PhotocraftApp) -> Option<LayerMaskView> {
    if !app.session.prefs().layer_mask_overlay.show {
        return None;
    }
    let st = app.session.active()?;
    // A channel or Quick Mask on its own is shown as it is.
    if st.doc.quick_mask.is_some() || matches!(st.channel_view.target, ChannelTarget::Alpha(_)) {
        return None;
    }
    let layer = st.active_layer.and_then(|id| st.doc.layer(id))?;
    if !layer.visible {
        return None;
    }
    let filter = match crate::panels::hr_mask_props::targeted(app, layer)? {
        // A layer with pixels of its own shows its hidden pixels tinted, like a vector mask
        // (`hr_vector_mask_view`); the rubylith is for layers without them.
        MaskRef::Layer if crate::hr_vector_mask_view::shows_pixel_mask(layer) => return None,
        MaskRef::Layer => false,
        MaskRef::Effect { .. } | MaskRef::Effects => true,
        MaskRef::Vector => return None,
    };
    // A switched-off mask hides nothing.
    let mask = photocraft_engine::mask_view_cmds::viewed_mask(layer, filter)?;
    mask.enabled.then_some(LayerMaskView { layer: layer.id, mode: MaskViewMode::Overlay, filter })
}
