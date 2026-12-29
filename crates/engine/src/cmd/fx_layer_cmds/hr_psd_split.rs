//! fork(live-effects, smart-objects-io): Effects in an order Photoshop doesn't have, written so they
//! look the same there (UPSTREAM.md › Fixes from the full app test).
//!
//! Imagine applies a layer's Effects in list order. Photoshop has one fixed order for its layer
//! effects, and always draws them after the Smart Filters. A list that looks the same in
//! Photoshop's order is left to the PSD writer, which writes it as ordinary, editable effects.
//! Any other is split where a Smart Object can hold the difference: the layer with the first
//! effects (and its filters) goes inside, the last effects go on the Smart Object. When no split
//! gives the same look the layer is written as the pixels it shows, and the save says so.
//! Imagine's own layer goes along each time, so reopening the PSD here changes nothing.

use photocraft_color::BlendMode;
use photocraft_doc::{Document, Effect, Effects, Layer, LayerContent, LayerMask, SmartFilter, SmartObject};
use photocraft_geom::Rect;
use photocraft_raster::Surface;

use super::hr_free_order::{render_scratch, stage_effect};

/// Largest difference (0–1) that counts as the same look, and the share of pixels allowed past it
/// (single anti-aliased edge pixels).
const TOLERANCE: f32 = 6.0 / 255.0;
const SHARE: f64 = 0.001;
/// Most places a list is tried split at: each costs a render of the layer.
const MAX_SPLITS: usize = 6;

/// `doc` with the layers Photoshop would show differently rewritten, and a line for each one that
/// had to become pixels. `None` when every layer can go as it is.
pub(crate) fn for_psd(doc: &Document, warnings: &mut Vec<String>) -> Option<Document> {
    let mut d = doc.clone();
    let mut layers = std::mem::take(&mut d.layers);
    let changed = walk(doc, &mut layers, warnings, 0);
    d.layers = layers;
    changed.then_some(d)
}

fn walk(doc: &Document, layers: &mut [Layer], warnings: &mut Vec<String>, depth: usize) -> bool {
    if depth > 256 {
        return false;
    }
    let mut changed = false;
    let mut base = false;
    for l in layers {
        // Photoshop hides a clipped layer with nothing under it to clip to; Imagine shows it.
        if l.clipped && !base {
            l.clipped = false;
            changed = true;
        }
        base = true;
        if let Some(w) = rewritten(doc, l, warnings) {
            *l = w;
            changed = true;
        } else if let Some(ch) = l.children_mut() {
            changed |= walk(doc, ch, warnings, depth + 1);
        }
    }
    changed
}

fn white(m: &LayerMask) -> bool {
    !m.enabled || (m.surface.tile_count() == 0 && m.surface.default_pixel().first().is_some_and(|v| *v >= 1.0))
}

/// The layer effect of `f` when it is one at full strength; `None` for a filter.
fn plain_style(f: &SmartFilter) -> Option<Effect> {
    (f.opacity >= 1.0 && f.blend == BlendMode::Normal).then(|| stage_effect(f)).flatten()
}

/// `l` as a PSD should hold it, when its Effects list needs it.
fn rewritten(doc: &Document, l: &Layer, warnings: &mut Vec<String>) -> Option<Layer> {
    let sm = l.filter_stack()?;
    if super::is_effect(sm) || !sm.filters_enabled || !l.effects.enabled {
        return None;
    }
    let shown: Vec<&SmartFilter> = sm.smart_filters.iter().filter(|f| f.visible && !photocraft_doc::is_vector_filter(f)).collect();
    let styles: Vec<Option<Effect>> = shown.iter().map(|f| plain_style(f)).collect();
    let smart = matches!(l.content, LayerContent::Smart(_));
    // One effect, or filters with at most one effect under them, go as they are.
    let first_style_after = styles.iter().skip_while(|s| s.is_some()).any(Option::is_some);
    let before = styles.iter().take_while(|s| s.is_some()).count();
    if !smart && !first_style_after && before <= 1 || smart && styles.iter().all(Option::is_none) {
        return None;
    }
    let plain_masks = l.effects.stage_masks.iter().all(|(_, m)| white(m)) && sm.filter_mask.as_ref().is_none_or(white);
    let look = shown.iter().any(|f| super::hr_look_group::is_look(f) && (f.opacity < 1.0 || f.blend != BlendMode::Normal));
    if plain_masks && !look {
        let all: Option<Vec<Effect>> = styles.iter().cloned().collect();
        if let Some(all) = all.filter(|_| !smart) {
            if opened_unchanged(l, &all) {
                return None;
            }
            let mut w = on_layer(l, &all);
            if same_look(doc, l, &w, None) {
                if super::hr_free_order::in_stack_order(top_first(&all)) == all {
                    return None;
                }
                // Same look there, but the list's own order goes along for Imagine.
                photocraft_io::hr_keep_layer(doc, l, &mut w);
                return Some(w);
            }
        }
        // Effects before the filters go on the layer inside: they too need Photoshop's order.
        let inside_ok = |n: usize| {
            let first: Vec<Effect> = styles.iter().take(n.min(before)).flatten().cloned().collect();
            first.len() <= 1 || cut(doc, l, &shown[..first.len()]).is_some_and(|px| same_look(doc, l, &on_layer(l, &first), Some(&px)))
        };
        let tail = styles.iter().rev().take_while(|s| s.is_some()).count();
        let masked = l.masks_in_stack() && (l.mask.as_ref().is_some_and(|m| !white(m)) || l.vector_mask.is_some());
        if !masked && !(l.fill_in_stack() && l.fill_opacity < 1.0) {
            for at in (shown.len() - tail..shown.len()).take(MAX_SPLITS) {
                let (Some(low), Some(high)) = (shown.get(..at), styles.get(at..)) else { continue };
                let high: Vec<Effect> = high.iter().flatten().cloned().collect();
                if (low.is_empty() && !smart) || !(smart || inside_ok(at)) {
                    continue;
                }
                // A Smart Object's own effects can't go inside it.
                if smart && low.iter().any(|f| stage_effect(f).is_some()) {
                    continue;
                }
                let Some(px) = cut(doc, l, low) else { continue };
                let mut raster = pixels(l, px.clone());
                raster.effects.items = top_first(&high);
                if !same_look(doc, l, &raster, None) {
                    continue;
                }
                if let Some(w) = photocraft_io::hr_as_smart_object(doc, l, low, px, top_first(&high)) {
                    return Some(w);
                }
            }
        }
        // Filters only above: the PSD writer makes a Smart Object of them, or pixels.
        if tail == 0 && !smart && inside_ok(shown.len()) {
            return None;
        }
    }
    let px = whole(doc, l)?;
    let mut w = pixels(l, px);
    // Effects moved out of the list may still sit on the layer.
    w.effects.items = l.effects.items.clone();
    if l.masks_in_stack() {
        w.mask = None;
        w.vector_mask = None;
    }
    if l.fill_in_stack() {
        w.fill_opacity = 1.0;
    }
    photocraft_io::hr_keep_layer(doc, l, &mut w);
    warnings.push(photocraft_io::hr_as_pixels_warning(&l.name));
    Some(w)
}

/// A PSD's own effects nobody has changed since it was opened: written back as they came.
fn opened_unchanged(l: &Layer, stack: &[Effect]) -> bool {
    l.effects.items.is_empty()
        && l.effects.psd_raw.as_ref().and_then(|r| photocraft_io::hr_effects_of_block(r)).is_some_and(|items| super::hr_free_order::in_stack_order(items) == stack)
}

/// Effects bottom first, the way Photoshop lists them: top first.
fn top_first(stack: &[Effect]) -> Vec<Effect> {
    stack.iter().rev().cloned().collect()
}

/// `l` with `fx` (bottom first) as ordinary layer effects instead of its list.
fn on_layer(l: &Layer, fx: &[Effect]) -> Layer {
    let mut c = l.clone();
    c.effects.live = None;
    c.effects.stage_masks.clear();
    c.effects.psd_raw = None;
    c.effects.items = top_first(fx);
    c
}

/// `l` as a pixel layer holding `px`, without Effects.
fn pixels(l: &Layer, px: Surface) -> Layer {
    let mut c = l.clone();
    c.content = LayerContent::Raster(px);
    c.effects = Effects { enabled: true, ..Default::default() };
    if c.blend == BlendMode::PassThrough {
        c.blend = BlendMode::Normal;
    }
    photocraft_io::hr_drop_content_blocks(&mut c);
    c
}

/// What `l`'s list shows when only `low` runs.
fn cut(doc: &Document, l: &Layer, low: &[&SmartFilter]) -> Option<Surface> {
    let mut sm: SmartObject = l.filter_stack()?.clone();
    sm.smart_filters = low.iter().map(|f| (*f).clone()).collect();
    crate::smart_cmds::render(doc, &sm).ok().flatten()
}

/// What `l`'s whole list shows.
fn whole(doc: &Document, l: &Layer) -> Option<Surface> {
    let sm = l.filter_stack()?;
    crate::smart_cmds::render(doc, sm).ok().flatten().or_else(|| sm.cache.clone())
}

/// Whether `other` looks like `l` (or like `px`, pixels of it) on its own.
fn same_look(doc: &Document, l: &Layer, other: &Layer, px: Option<&Surface>) -> bool {
    let alone = |l: &Layer| {
        let mut l = l.clone();
        l.opacity = 1.0;
        l.visible = true;
        l.clipped = false;
        l.blend = BlendMode::Normal;
        l
    };
    let a = match px {
        Some(px) => pixels(l, px.clone()),
        None => l.clone(),
    };
    let shown = l.live_view().or_else(|| l.surface()).map_or(doc.bounds(), Surface::content_bounds);
    let area: Rect = shown.inflate(2).intersect(&doc.bounds());
    if area.is_empty() {
        return true;
    }
    let (Ok(a), Ok(b)) = (render_scratch(doc, vec![alone(&a)], area), render_scratch(doc, vec![alone(other)], area)) else { return false };
    let (n, alpha) = (a.channels().max(1), a.format().alpha);
    let (a, b) = (a.read_region(area), b.read_region(area));
    let off = a
        .chunks_exact(n)
        .zip(b.chunks_exact(n))
        .filter(|(p, q)| {
            let (pa, qa) = if alpha { (p.last().copied().unwrap_or(1.0), q.last().copied().unwrap_or(1.0)) } else { (1.0, 1.0) };
            let colours = if alpha { n - 1 } else { n };
            (pa - qa).abs() > TOLERANCE || p.iter().zip(q.iter()).take(colours).any(|(x, y)| (x * pa - y * qa).abs() > TOLERANCE)
        })
        .count();
    off as f64 <= (a.len() / n) as f64 * SHARE
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use photocraft_color::{BlendMode, Color};
    use photocraft_doc::{Document, Effect, FxCommon, FxPaint, LayerContent, LayerId, Satin, Shadow, StrokeFx, StrokePosition};
    use serde_json::json;

    /// The document a PSD of `doc` shows outside Imagine: Imagine's own layers in it are ignored.
    fn elsewhere(doc: &Document) -> (Document, Vec<String>) {
        let (out, mut notes) = crate::file_cmds::for_file(doc, "a.psd", None);
        let r = photocraft_io::export(&out, "a.psd", &Default::default()).unwrap();
        notes.extend(r.warnings.into_iter().filter(|w| w.contains("saved as pixels")));
        let mut bytes = r.bytes;
        let mut i = 0;
        while let Some(at) = bytes[i..].windows(8).position(|w| w == b"PHOTOLY1" || w == b"PHOTOLYH") {
            bytes[i + at + 7] = b'0';
            i += at + 8;
        }
        (photocraft_io::import("a.psd", &bytes).unwrap().document, notes)
    }

    fn difference(a: &Document, b: &Document) -> f32 {
        let fmt = a.pixel_format();
        let (x, y) = (crate::file_cmds::flattened(a, fmt), crate::file_cmds::flattened(b, fmt));
        let (x, y) = (x.read_region(a.bounds()), y.read_region(a.bounds()));
        let n = x.iter().zip(&y).filter(|(p, q)| (*p - *q).abs() > 0.05).count();
        n as f32 / x.len() as f32
    }

    /// A pink square on white; its layer is active.
    fn square() -> (Session, LayerId) {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "background": "white"})).unwrap();
        let id = s.execute("layer.new.layer", json!({})).unwrap()["layer"].as_u64().unwrap();
        s.execute("select.rect", json!({"x": 16, "y": 16, "width": 32, "height": 32})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#ff77e4"})).unwrap();
        s.execute("select.deselect", json!({})).unwrap();
        (s, LayerId(id))
    }

    fn add(s: &mut Session, id: LayerId, fx: &Effect) {
        s.edit("effect", |doc, _| {
            let l = doc.layer_mut(id).unwrap();
            l.effects.items.push(fx.clone());
            super::super::stack_styles(l, None);
            Ok(())
        })
        .unwrap();
    }

    fn effects() -> Vec<Effect> {
        let common = || FxCommon::new(BlendMode::Normal, 1.0);
        let shadow = |angle: f32| Shadow {
            common: common(),
            color: Color::rgb(0.0, 0.0, 0.5),
            angle,
            use_global_light: false,
            distance: 6.0,
            spread: 0.0,
            size: 0.0,
            contour: Default::default(),
            anti_alias: true,
            noise: 0.0,
            knocks_out: true,
        };
        vec![
            Effect::DropShadow(shadow(120.0)),
            Effect::InnerShadow(shadow(30.0)),
            Effect::Stroke(StrokeFx {
                common: common(),
                size: 4.0,
                position: StrokePosition::Outside,
                paint: FxPaint::Color(Color::rgb(0.0, 0.6, 0.0)),
                overprint: false,
            }),
            Effect::ColorOverlay { common: FxCommon::new(BlendMode::Normal, 0.7), color: Color::rgb(0.9, 0.8, 0.0) },
            Effect::Satin(Satin {
                common: common(),
                color: Color::rgb(0.0, 0.0, 0.0),
                angle: 20.0,
                distance: 8.0,
                size: 2.0,
                contour: Default::default(),
                anti_alias: true,
                invert: false,
            }),
        ]
    }

    /// 41 of 90 pairs of layer effects changed look in a PSD: Photoshop has its own fixed order.
    #[test]
    fn two_effects_in_any_order_look_the_same_in_a_psd() {
        let all = effects();
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                let (mut s, id) = square();
                add(&mut s, id, a);
                add(&mut s, id, b);
                let doc = s.active().unwrap().doc.clone();
                let (there, _) = elsewhere(&doc);
                let d = difference(&doc, &there);
                assert!(d < 0.01, "effects {i} then {j}: {d} of the picture changed");
            }
        }
    }

    #[test]
    fn a_shadow_over_a_blur_stays_editable_and_looks_the_same() {
        let (mut s, id) = square();
        s.execute("filter.blur.gaussianBlur", json!({"radius": 3})).unwrap();
        add(&mut s, id, &effects()[0]);
        let doc = s.active().unwrap().doc.clone();
        let (there, notes) = elsewhere(&doc);
        assert!(notes.is_empty(), "nothing turned to pixels: {notes:?}");
        let top = there.layers.last().unwrap();
        assert!(matches!(&top.content, LayerContent::Smart(sm) if sm.smart_filters.len() == 1), "a Smart Object with the blur");
        assert_eq!(top.effects.items.len(), 1, "and the shadow on it");
        assert!(difference(&doc, &there) < 0.01);
        // Imagine gets its own layer back.
        let (out, _) = crate::file_cmds::for_file(&doc, "a.psd", None);
        let bytes = photocraft_io::export(&out, "a.psd", &Default::default()).unwrap().bytes;
        let back = photocraft_io::import("a.psd", &bytes).unwrap().document;
        assert_eq!(back.layers.last().unwrap().filter_stack().unwrap().smart_filters.len(), 2);
    }

    #[test]
    fn a_layer_that_becomes_pixels_is_reported() {
        let (mut s, id) = square();
        add(&mut s, id, &effects()[0]);
        s.execute("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
        add(&mut s, id, &effects()[2]);
        s.execute("filter.blur.gaussianBlur", json!({"radius": 2})).unwrap();
        let doc = s.active().unwrap().doc.clone();
        let (there, notes) = elsewhere(&doc);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(difference(&doc, &there) < 0.01);
    }

    /// Invert, Black & White, Threshold… on an Adjustment Layer were gone from a PSD the app saved.
    #[test]
    fn adjustment_layers_keep_their_look_in_a_psd() {
        for (cmd, p) in [
            ("image.adjustments.invert", json!({})),
            ("image.adjustments.blackWhite", json!({})),
            ("image.adjustments.threshold", json!({"level": 128})),
            ("image.adjustments.posterize", json!({"levels": 3})),
            ("filter.other.colorToAlpha", json!({"color": "#ff77e4"})),
        ] {
            let (mut s, _) = square();
            s.execute("layer.new.effectLayer", json!({})).unwrap();
            s.execute(cmd, p).unwrap();
            let doc = s.active().unwrap().doc.clone();
            let (there, _) = elsewhere(&doc);
            assert!(difference(&doc, &there) < 0.01, "{cmd}");
            // And in Imagine: layers hidden under a see-through picture show again.
            let (out, _) = crate::file_cmds::for_file(&doc, "a.psd", None);
            let bytes = photocraft_io::export(&out, "a.psd", &Default::default()).unwrap().bytes;
            let back = photocraft_io::import("a.psd", &bytes).unwrap().document;
            let seen = |d: &Document| d.layers.iter().map(|l| l.visible).collect::<Vec<_>>();
            assert_eq!(seen(&back), seen(&doc), "{cmd}");
        }
    }

    #[test]
    fn a_clipped_layer_with_nothing_under_it_still_shows() {
        let (mut s, id) = square();
        s.edit("clip", |doc, _| {
            let l = doc.remove(id).unwrap();
            let mut g = photocraft_doc::Layer::group("Vector 1", vec![l]);
            g.children_mut().unwrap()[0].clipped = true;
            doc.layers.push(g);
            Ok(())
        })
        .unwrap();
        let doc = s.active().unwrap().doc.clone();
        assert!(difference(&doc, &elsewhere(&doc).0) < 0.01);
    }
}
