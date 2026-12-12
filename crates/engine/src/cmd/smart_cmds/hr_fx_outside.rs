//! fork(smart-objects-io, live-effects): Convert to Smart Object with `{"effects":"outside"}` (UPSTREAM.md › Effects on Convert
//! to Smart Object). The converted layers' live effects (filters and layer effects, each with its
//! own mask, plus the overall Effects mask) leave the contents and become the Smart Object's own
//! effect list, so they apply to the Smart Object from outside.

use photocraft_doc::{Effect, Layer, LayerContent, LayerMask, SmartFilter};
use serde_json::{Value, json};

use crate::fx_layer_cmds::{STAGE_ID, has_any_effects, stage_id};

/// Effects taken off one layer.
pub(super) struct Taken {
    filters: Vec<SmartFilter>,
    filter_mask: Option<LayerMask>,
    filters_enabled: bool,
    stage_masks: Vec<(u64, LayerMask)>,
    items: Vec<Effect>,
    enabled: bool,
    psd_raw: Option<std::sync::Arc<Vec<u8>>>,
}

/// Whether converting `l` could move effects out of it: a layer that is not a Smart Object
/// itself (a Smart Object keeps its own list inside the new one) with live effects or layer
/// effects.
pub fn has_movable_effects(l: &Layer) -> bool {
    if matches!(l.content, LayerContent::Smart(_)) {
        return false;
    }
    has_any_effects(l) || l.effects.live.as_ref().is_some_and(|sm| !sm.smart_filters.is_empty())
}

/// Take `l`'s effects off it (it then shows its own pixels only).
pub(super) fn take(l: &mut Layer) -> Option<Taken> {
    if !has_movable_effects(l) {
        return None;
    }
    let live = l.effects.live.take();
    let (filters, filter_mask, filters_enabled) = match live {
        Some(sm) => {
            let sm = *sm;
            (sm.smart_filters, sm.filter_mask, sm.filters_enabled)
        }
        None => (Vec::new(), None, true),
    };
    Some(Taken {
        filters,
        filter_mask,
        filters_enabled,
        stage_masks: std::mem::take(&mut l.effects.stage_masks),
        items: std::mem::take(&mut l.effects.items),
        enabled: l.effects.enabled,
        psd_raw: l.effects.psd_raw.take(),
    })
}

fn set_id(f: &mut SmartFilter, id: u64) {
    if !f.params.is_object() {
        f.params = json!({});
    }
    if let Some(o) = f.params.as_object_mut() {
        o.insert(STAGE_ID.into(), Value::from(id));
    }
}

/// Put the effects taken off the converted layers (bottom to top) on the Smart Object `so`, in
/// that order. Stage ids are renumbered so two layers' effects can't share a mask. True when
/// anything moved (the Smart Object then needs a re-render).
pub(super) fn put(so: &mut Layer, taken: Vec<Taken>) -> bool {
    if taken.is_empty() {
        return false;
    }
    let single = taken.len() == 1;
    let mut next = 0u64;
    let mut filters = Vec::new();
    let mut stage_masks = Vec::new();
    let mut filter_mask = None;
    let mut filters_enabled = false;
    let mut items = Vec::new();
    let mut enabled = false;
    let mut psd_raw = None;
    for t in taken {
        for mut f in t.filters {
            next += 1;
            let mask = stage_id(&f).and_then(|old| t.stage_masks.iter().find(|(m, _)| *m == old)).map(|(_, m)| m.clone());
            set_id(&mut f, next);
            stage_masks.push((next, mask.unwrap_or_else(LayerMask::reveal_all)));
            filters.push(f);
        }
        if filter_mask.is_none() {
            filter_mask = t.filter_mask;
        }
        filters_enabled |= t.filters_enabled;
        enabled |= t.enabled && !t.items.is_empty();
        items.extend(t.items);
        // The PSD effects block describes one layer's list only.
        if single {
            psd_raw = t.psd_raw;
        }
    }
    let LayerContent::Smart(sm) = &mut so.content else { return false };
    sm.smart_filters = filters;
    sm.filter_mask = filter_mask;
    sm.filters_enabled = filters_enabled || sm.smart_filters.is_empty();
    so.effects.stage_masks = stage_masks;
    if !items.is_empty() {
        so.effects.items = items;
        so.effects.enabled = enabled;
        so.effects.psd_raw = psd_raw;
    }
    true
}

/// Whether Convert to Smart Object with params `p` (no `effects`) would convert a layer whose
/// effects could stay outside, so the app asks where they go.
pub fn convert_has_effects(s: &crate::Session, p: &Value) -> bool {
    let Ok(explicit) = crate::commands::explicit_layer(s, p) else { return false };
    let ids = match explicit {
        Some(id) => vec![id],
        None => crate::layer_multi_cmds::selected(s),
    };
    let Some(d) = s.active() else { return false };
    crate::layer_multi_cmds::top_level(&d.doc, &ids).iter().filter_map(|id| d.doc.layer(*id)).any(has_movable_effects)
}
