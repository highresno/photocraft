//! fork: Keep quality when transforming (UPSTREAM.md › Keep quality when transforming).
//!
//! With Preferences ▸ General ▸ Keep Quality When Transforming on, a Free Transform that scales,
//! rotates, skews or distorts one whole pixel layer first turns that layer into a smart object.
//! The smart object keeps the original pixels and only stores where they go, so scaling down and
//! back up, or turning several times, never blurs the picture. Moves, selections, masks, several
//! layers and layers the transform made itself stay as upstream has them. The conversion and the
//! transform are folded into one undo step.

use photocraft_doc::{LayerContent, LayerId};
use serde_json::json;

use super::{PhotocraftApp, TransformSession, corners};

/// Before the commit: convert `t`'s layer when it qualifies, and point `t` at the smart object.
/// True when a conversion happened (pass it to [`after`]).
pub(super) fn before(app: &mut PhotocraftApp, t: &mut TransformSession) -> bool {
    if !app.session.prefs().general.keep_quality_when_transforming
        || t.made.is_some()
        || t.target.is_some()
        || t.warp.is_some()
        || (!t.layers.is_empty() && t.layers != [t.layer])
        || is_move_only(t.rect, t.quad)
    {
        return false;
    }
    let Some(st) = app.session.active() else { return false };
    let id = LayerId(t.layer);
    let qualifies = st.doc.selection.is_none()
        && !st.doc.is_background(id)
        && st.doc.layer(id).is_some_and(|l| matches!(l.content, LayerContent::Raster(_)) && l.frame.is_none());
    if !qualifies {
        return false;
    }
    let Ok(v) = app.run("layer.smartObjects.convertToSmartObject", json!({"layer": t.layer})) else { return false };
    let Some(new_id) = v.get("layer").and_then(serde_json::Value::as_u64) else { return false };
    t.layer = new_id;
    if !t.layers.is_empty() {
        t.layers = vec![new_id];
    }
    true
}

/// After a transform that landed as its own step: fold the conversion into it, so one Undo
/// takes back both.
pub(super) fn after(app: &mut PhotocraftApp, converted: bool) {
    if converted && let Some(st) = app.session.active_mut() {
        st.history.purge_last();
    }
}

/// The box only moved: every corner shifted by the same amount (no resampling worth keeping).
fn is_move_only(rect: [f64; 4], quad: [[f64; 2]; 4]) -> bool {
    let c = corners(rect);
    let (dx, dy) = (quad[0][0] - c[0][0], quad[0][1] - c[0][1]);
    quad.iter().zip(c.iter()).all(|(q, c)| (q[0] - c[0] - dx).abs() < 1e-6 && (q[1] - c[1] - dy).abs() < 1e-6)
}

#[cfg(test)]
mod tests {
    use super::is_move_only;

    #[test]
    fn a_plain_move_is_not_a_scale() {
        let r = [0.0, 0.0, 10.0, 20.0];
        assert!(is_move_only(r, [[5.0, 3.0], [15.0, 3.0], [15.0, 23.0], [5.0, 23.0]]));
        assert!(!is_move_only(r, [[0.0, 0.0], [5.0, 0.0], [5.0, 10.0], [0.0, 10.0]]));
    }
}
