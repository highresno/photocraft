//! fork(live-effects): Photoshop-style adjustment layers (Curves Layer, Levels Layer …) are gone
//! from Imagine (UPSTREAM.md › Adjustments are live effects). An opened file's adjustment layer
//! becomes an Adjustment Layer (After Effects style) holding that adjustment as its one effect,
//! keeping the layer's name, mask, opacity, blend mode and clipping ([`adopt`]). A PSD save writes
//! an Adjustment Layer whose effects are all such adjustments back as Photoshop adjustment layers
//! ([`for_psd`]), so Photoshop can still edit them.

use photocraft_color::BlendMode;
use photocraft_doc::{Adjustment, Document, Layer, LayerContent, LayerId, LayerMask, SmartFilter};
use serde_json::{Value, json};

/// The adjustments Photoshop has as adjustment layers: these round-trip through a PSD.
pub(super) const LAYER_KINDS: &[&str] = &[
    "brightnessContrast",
    "levels",
    "curves",
    "exposure",
    "vibrance",
    "hueSaturation",
    "colorBalance",
    "blackWhite",
    "photoFilter",
    "channelMixer",
    "colorLookup",
    "invert",
    "posterize",
    "threshold",
    "gradientMap",
    "selectiveColor",
];

/// The command and params of the live effect that does what `adj` does; `None` when it can't be
/// one (an adjustment Imagine can't render, or a Color Lookup whose file isn't in the layer).
fn effect_of(adj: &Adjustment) -> Option<(String, Value)> {
    let kind = crate::commands::adjustment_kind(adj);
    if !LAYER_KINDS.contains(&kind) {
        return None;
    }
    // `adjustment_kind` reads anything unknown as Invert: only the real Invert is one.
    if kind == "invert" && !matches!(adj, Adjustment::Invert) {
        return None;
    }
    let mut params = crate::adjust_params::to_params(adj);
    if let Adjustment::ColorLookup { name, source, .. } = adj {
        // The effect re-reads its table from the file's bytes; without them it would show nothing.
        let src = source.as_ref()?;
        let format = match src.format {
            photocraft_doc::adjust::LutFormat::Cube => "cube",
            photocraft_doc::adjust::LutFormat::ThreeDl => "3dl",
            photocraft_doc::adjust::LutFormat::Look => "look",
        };
        params["data"] = json!(photocraft_paint::tile::b64_encode(&src.bytes));
        params["dataEncoding"] = json!("base64");
        params["lutFormat"] = json!(format);
        params["fileName"] = json!(if name.is_empty() { format!("lut.{format}") } else { name.clone() });
    }
    Some((format!("image.adjustments.{kind}"), params))
}

/// Every adjustment layer of `layers` (groups included), bottom to top.
fn adjustment_ids(layers: &[Layer], out: &mut Vec<LayerId>) {
    for l in layers {
        if matches!(l.content, LayerContent::Adjustment(_)) {
            out.push(l.id);
        }
        if let Some(ch) = l.children() {
            adjustment_ids(ch, out);
        }
    }
}

/// Whether opening a file converts its adjustment layers. On since Adjustment Layers of plain
/// colour adjustments draw per tile like Photoshop's (hr_pointwise): five of them at 24 MP take
/// about 11 ms per brush dab (`hr_effect_layer_tests`, timing run).
const CONVERT_ON_OPEN: bool = true;

/// [`adopt`] when opening a file, once [`CONVERT_ON_OPEN`] is on.
pub fn adopt_on_open(doc: &mut Document) {
    if CONVERT_ON_OPEN {
        adopt(doc);
    }
}

/// Turns every adjustment layer of `doc` into an Adjustment Layer with that adjustment as its
/// effect. One that can't be an effect stays as it is (it still renders).
pub fn adopt(doc: &mut Document) {
    let mut ids = Vec::new();
    adjustment_ids(&doc.layers, &mut ids);
    for id in ids {
        let Some(original) = doc.layer(id).cloned() else { continue };
        let LayerContent::Adjustment(adj) = &original.content else { continue };
        let Some((command, params)) = effect_of(adj) else { continue };
        let fresh = super::effect_layer(doc, &original.name);
        let Some(l) = doc.layer_mut(id) else { continue };
        l.content = fresh.content;
        l.locks.position = true;
        let sf = SmartFilter { command, params, blend: BlendMode::Normal, opacity: 1.0, visible: true };
        if crate::smart_cmds::add_smart_filter(doc, id, sf, None).is_err() {
            // Couldn't render: keep the layer as it came.
            if let Some(l) = doc.layer_mut(id) {
                *l = original;
            }
            continue;
        }
        // Drawn per tile: the render made on the way is not shown, so it isn't kept.
        if doc.layer(id).is_some_and(|l| super::draws_per_tile(doc, l)) {
            super::set_render(doc, id, None);
        }
    }
}

/// Whether `m` hides nothing (or is off).
fn white(m: &LayerMask) -> bool {
    !m.enabled || (m.surface.tile_count() == 0 && m.surface.default_pixel().first().is_some_and(|v| *v >= 1.0))
}

/// The adjustments of Adjustment Layer `l`, bottom first, when every effect it shows is one
/// Photoshop has as an adjustment layer, at full strength and without its own mask or channel
/// limit; `None` otherwise (the layer goes to PSD as before).
fn adjustments_of(l: &Layer, doc: &Document) -> Option<Vec<Adjustment>> {
    let LayerContent::Smart(sm) = &l.content else { return None };
    if !super::is_effect(sm) || !sm.filters_enabled || sm.filter_mask.as_ref().is_some_and(|m| !white(m)) {
        return None;
    }
    if !l.effects.stage_masks.iter().all(|(_, m)| white(m)) {
        return None;
    }
    let mut out = Vec::new();
    for f in sm.smart_filters.iter().filter(|f| f.visible) {
        let kind = f.command.strip_prefix("image.adjustments.")?;
        if !LAYER_KINDS.contains(&kind) || f.opacity < 1.0 || f.blend != BlendMode::Normal {
            return None;
        }
        let mut p = f.params.clone();
        if let Some(o) = p.as_object_mut() {
            if o.contains_key("__hrChannels") {
                return None;
            }
            o.retain(|k, _| !k.starts_with("__"));
        }
        out.push(crate::adjust_params::from_params(kind, &p, None, doc.mode).ok()?);
    }
    (!out.is_empty()).then_some(out)
}

/// An adjustment layer named `name` doing `adj`.
fn adjustment_layer(name: &str, adj: Adjustment) -> Layer {
    Layer::new(name, LayerContent::Adjustment(adj))
}

/// Replaces the eligible Adjustment Layers of `layers` (see [`adjustments_of`]); true when any was.
fn convert(doc: &Document, layers: &mut Vec<Layer>) -> bool {
    let mut changed = false;
    let mut i = 0;
    while i < layers.len() {
        if let Some(ch) = layers.get_mut(i).and_then(Layer::children_mut) {
            let mut ch = std::mem::take(ch);
            changed |= convert(doc, &mut ch);
            if let Some(c) = layers.get_mut(i).and_then(Layer::children_mut) {
                *c = ch;
            }
        }
        let Some(l) = layers.get(i) else { break };
        let Some(adjs) = adjustments_of(l, doc) else {
            i += 1;
            continue;
        };
        let plain = l.opacity >= 1.0 && l.blend == BlendMode::Normal && l.mask.is_none() && l.vector_mask.is_none();
        let mut written: Vec<Layer> = if adjs.len() == 1 || plain {
            // One adjustment keeps the whole layer; several at full strength stack as they ran.
            let n = adjs.len();
            adjs.into_iter()
                .enumerate()
                .map(|(k, adj)| {
                    let mut a = l.clone();
                    if n > 1 {
                        a.id = LayerId::fresh();
                        a.name = format!("{} {}", l.name, k + 1);
                    }
                    a.content = LayerContent::Adjustment(adj);
                    a.locks.position = false;
                    a.effects = photocraft_doc::Effects { enabled: true, ..Default::default() };
                    a
                })
                .collect()
        } else if l.clipped {
            // Several, faded or masked, and clipped: Photoshop has no clipped group to hold them.
            i += 1;
            continue;
        } else {
            // Several, faded or masked: a pass-through group carries the strength and the mask.
            let children = adjs.into_iter().map(|adj| adjustment_layer(&l.name, adj)).collect();
            let mut g = Layer::group(l.name.clone(), children);
            g.id = l.id;
            g.visible = l.visible;
            g.opacity = l.opacity;
            g.mask = l.mask.clone();
            g.vector_mask = l.vector_mask.clone();
            if l.blend != BlendMode::Normal {
                i += 1;
                continue;
            }
            vec![g]
        };
        let n = written.len();
        layers.splice(i..=i, written.drain(..));
        i += n;
        changed = true;
    }
    changed
}

/// `doc` for a PSD save, its Adjustment Layers of Photoshop adjustments written as Photoshop
/// adjustment layers; `None` when it has none.
pub fn for_psd(doc: &Document) -> Option<Document> {
    if !super::any(doc) {
        return None;
    }
    let mut d = doc.clone();
    let mut layers = std::mem::take(&mut d.layers);
    let changed = convert(doc, &mut layers);
    d.layers = layers;
    changed.then_some(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc_with(adj: Adjustment) -> (Document, LayerId) {
        let mut d = Document::new("t", photocraft_geom::Size::new(8, 8), photocraft_doc::ColorMode::Rgb, photocraft_doc::SampleType::U8);
        d.layers.push(Layer::raster("Background", d.pixel_format()));
        let mut l = adjustment_layer("Curves 1", adj);
        l.opacity = 0.5;
        l.clipped = true;
        let id = l.id;
        d.layers.push(l);
        (d, id)
    }

    #[test]
    fn an_opened_adjustment_layer_becomes_an_adjustment_layer_with_that_effect() {
        let (mut d, id) = doc_with(Adjustment::Invert);
        adopt(&mut d);
        let l = d.layer(id).expect("kept its id");
        assert!(crate::fx_layer_cmds::is_effect_layer(l), "now an Adjustment Layer");
        let LayerContent::Smart(sm) = &l.content else { panic!("not a smart object") };
        assert_eq!(sm.smart_filters.first().map(|f| f.command.as_str()), Some("image.adjustments.invert"));
        assert!(l.clipped && l.opacity < 1.0 && l.name == "Curves 1", "keeps clipping, opacity and name");
    }

    #[test]
    fn a_psd_save_writes_it_back_as_a_photoshop_adjustment_layer() {
        let (mut d, id) = doc_with(Adjustment::Invert);
        adopt(&mut d);
        let out = for_psd(&d).expect("converted");
        let l = out.layers.iter().find(|l| l.id == id).expect("same layer");
        assert!(matches!(l.content, LayerContent::Adjustment(Adjustment::Invert)));
        assert!(l.clipped && l.opacity < 1.0);
    }
}
