//! fork(masks): one mask system (UPSTREAM.md › One mask system). Every mask, whatever it sits on (the
//! layer, one effect, the whole Effects list) or is (pixels, a path), has the same Density,
//! Feather and Expand and shows the same overlay while selected. This file holds the pieces the
//! upstream commands lack: the Effects list's own mask options and the global overlay switch.

use photocraft_doc::{LayerId, LayerMask};
use serde_json::{Value, json};

use crate::{EngineError, Result, Session};

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: crate::layer_mask_props_cmds::EDIT.into(), msg: msg.into() }
}

/// `layer.layerMask.edit` with `"mask":"effects"`: Density (0..1), Feather and Expand of the
/// layer's Effects mask. A mask not painted yet is made (all white) so the values stay.
pub(crate) fn edit_effects_mask(s: &mut Session, id: LayerId, (density, feather, expand): (Option<f32>, Option<f32>, Option<f32>)) -> Result<Value> {
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let layer = st.doc.layer(id).ok_or(EngineError::NoLayer(id))?;
    let sm = layer.filter_stack().ok_or_else(|| bad("the layer has no Effects"))?;
    let reveal = LayerMask::reveal_all();
    let mask = sm.filter_mask.as_ref().unwrap_or(&reveal);
    let (density, feather, expand) = (density.unwrap_or(mask.density), feather.unwrap_or(mask.feather), expand.unwrap_or(mask.expand));
    if (density, feather, expand) != (mask.density, mask.feather, mask.expand) {
        s.edit("Edit Layer Mask", |doc, _| {
            let layer = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
            let sm = layer.filter_stack_mut().ok_or_else(|| bad("the layer has no Effects"))?;
            let mask = sm.filter_mask.get_or_insert_with(LayerMask::reveal_all);
            (mask.density, mask.feather, mask.expand) = (density, feather, expand);
            crate::smart_cmds::refresh(doc, id).map(|_| ())
        })?;
    }
    Ok(json!({"layer": id.0, "mask": "effects", "density": density * 100.0, "feather": feather, "expand": expand}))
}

/// `\`: show or hide the overlay of every selected mask, for all masks at once (a preference,
/// not an undo step).
pub(crate) fn toggle_overlay(s: &mut Session) -> Value {
    let show = !s.prefs().layer_mask_overlay.show;
    s.edit_prefs(|p| p.layer_mask_overlay.show = show);
    json!({"show": show})
}
