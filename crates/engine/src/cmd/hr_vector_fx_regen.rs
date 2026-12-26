//! fork(vector-effects): regenerating the shapes a Vector layer's effects draw ([`refresh`]), and moving
//! effect points with the layer (part of `hr_vector_fx`).

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use photocraft_color::{BlendMode, Color};
use photocraft_doc::{Document, Layer, LayerContent, LayerId, LayerMask, ShapeLayer, SmartFilter};
use serde_json::{Value, json};
use vectorcraft_geom::PathData;

use super::{
    Ctx, FX, HIDDEN, Look, KEY, MAX_GENERATED, OF, Op, SYMMETRY, attr, copy, generated_marker, geometry, has_vector_stages, is_generated, masks, migrate, more,
    ops_of, own_fill, pieces, remembered_fills, shape, staged_ops, with_attr,
};
use crate::cmd::hr_vector_tools_cmds::path_data;
use crate::vector_cmds::refresh_shape;

/// The source shapes in Vector layer `v` (not generated), document order.
pub(super) fn sources(v: &Layer) -> Vec<&Layer> {
    fn rec<'a>(layers: &'a [Layer], out: &mut Vec<&'a Layer>) {
        for l in layers {
            if let Some(c) = l.children() {
                rec(c, out);
            } else if matches!(l.content, LayerContent::Shape(_)) && !is_generated(l) {
                out.push(l);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(c) = v.children() {
        rec(c, &mut out);
    }
    out
}

/// The box round shape `l`'s anchors: [x0, y0, x1, y1].
pub(super) fn anchor_box(l: &Layer) -> Option<[f64; 4]> {
    let LayerContent::Shape(sh) = &l.content else { return None };
    let mut b: Option<[f64; 4]> = None;
    for k in sh.path.subpaths.iter().flat_map(|sp| sp.knots.iter()) {
        let r = b.get_or_insert([k.anchor.x, k.anchor.y, k.anchor.x, k.anchor.y]);
        *r = [r[0].min(k.anchor.x), r[1].min(k.anchor.y), r[2].max(k.anchor.x), r[3].max(k.anchor.y)];
    }
    b
}

/// fork(vector-effects): when an edit moves every shape of a Vector layer by the same amount (the layer itself
/// was moved: it is the active layer, or it has more than one shape and all moved together), the
/// points its effects place on the image (Symmetry's axis, Repeat's centre, Lattice Warp's grid)
/// move with them. A move of one shape inside the layer leaves the axis where it is, so the shape
/// moves relative to its mirror (UPSTREAM.md › Vector Effects test notes).
pub fn follow_layer_move(before: &Document, doc: &mut Document, active: Option<LayerId>) {
    let moved: Vec<(LayerId, [f64; 2])> = doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| crate::hr_vector_layer::is_vector_layer(l) && has_vector_stages(l))
        .filter_map(|(_, _, l)| {
            let old = before.layer(l.id)?;
            let (now, was) = (sources(l), sources(old));
            if now.is_empty() || now.len() != was.len() || !(active == Some(l.id) || now.len() > 1) {
                return None;
            }
            let mut d: Option<[f64; 2]> = None;
            for (a, b) in now.iter().zip(&was) {
                if a.id != b.id {
                    return None;
                }
                let (na, nb) = (anchor_box(a)?, anchor_box(b)?);
                let dd = [na[0] - nb[0], na[1] - nb[1]];
                let same_size = ((na[2] - na[0]) - (nb[2] - nb[0])).abs() < 1e-6 && ((na[3] - na[1]) - (nb[3] - nb[1])).abs() < 1e-6;
                if !same_size || d.is_some_and(|d| (d[0] - dd[0]).abs() > 1e-6 || (d[1] - dd[1]).abs() > 1e-6) {
                    return None;
                }
                d = Some(dd);
            }
            d.filter(|d| (d[0].abs() > 1e-9 || d[1].abs() > 1e-9) && d.iter().all(|v| v.is_finite())).map(|d| (l.id, d))
        })
        .collect();
    for (vid, d) in moved {
        let Some(sm) = doc.layer_mut(vid).and_then(|l| l.effects.live.as_deref_mut()) else { continue };
        for f in &mut sm.smart_filters {
            let keys: &[(&str, usize)] = match f.command.as_str() {
                SYMMETRY | more::REPEAT => &[("center", 2)],
                more::LATTICE => &[("rect", 4)],
                _ => continue,
            };
            for (key, n) in keys {
                if let Some(Value::Array(a)) = f.params.get_mut(*key)
                    && a.len() == *n
                {
                    for (i, v) in a.iter_mut().enumerate() {
                        if let Some(x) = v.as_f64() {
                            *v = json!(x + d[i % 2]);
                        }
                    }
                }
            }
        }
    }
}

/// fork(vector-effects): what shape `l`'s pixel effects are (settings, switches, masks), for [`key_of`].
pub(super) fn pixel_effects_print(l: &Layer) -> String {
    let mut out = format!("{}|{:?}", l.effects.enabled, l.effects.items);
    if let Some(sm) = l.effects.live.as_deref() {
        out += &format!("|{}|{}", sm.filters_enabled, serde_json::to_string(&sm.smart_filters).unwrap_or_default());
        if let Some(m) = &sm.filter_mask {
            out += &format!("|{:?}", crate::fx_layer_cmds::mask_fingerprint(m));
        }
    }
    for (id, m) in &l.effects.stage_masks {
        out += &format!("|{id}:{:?}", crate::fx_layer_cmds::mask_fingerprint(m));
    }
    out
}

pub(super) fn key_of(ops: &[Op], masks: &[[u8; 32]], srcs: &[&Layer], remembered: &std::collections::HashMap<u64, f32>) -> String {
    let mut h = DefaultHasher::new();
    format!("{ops:?}").hash(&mut h);
    masks.hash(&mut h);
    for l in srcs {
        if let LayerContent::Shape(sh) = &l.content {
            l.id.0.hash(&mut h);
            format!("{:?}{:?}{:?}{}{}{:?}{}", sh.path, sh.fill, sh.stroke, l.visible, l.opacity, l.blend, own_fill(l, remembered)).hash(&mut h);
            format!("{:?}", shape::own_ops(l)).hash(&mut h);
            // fork(vector-effects): the shape's pixel effects too: their results carry them, so a blur added to a
            // shape under Roughen shows at once (UPSTREAM.md › Effects work the same everywhere).
            pixel_effects_print(l).hash(&mut h);
        }
    }
    format!("{:016x}", h.finish())
}

/// What a Vector layer's own effects do for one on/off combination of its masked effects
/// (hr_vector_fx_masks): the layer's vector effects that run, the Color Overlay, and what Repeat
/// along a path, Blend and Trim Path need from all its shapes.
pub(super) struct LayerVariant<'s> {
    ops: Vec<Op>,
    overlay: Option<Color>,
    guide_id: Option<LayerId>,
    guide_pd: Option<PathData>,
    /// fork(vector-effects): the shape Blend's steps follow (it only guides) and its outline.
    spine_id: Option<LayerId>,
    spine_pd: Option<PathData>,
    blends: bool,
    chain: Vec<&'s Layer>,
    trim_at: Option<usize>,
    runs: Vec<(LayerId, f64)>,
    run_total: f64,
}

impl<'s> LayerVariant<'s> {
    /// The shape Blend blends shape `id` into: the next one up.
    fn next_after(&self, id: LayerId) -> Option<&'s ShapeLayer> {
        if !self.blends {
            return None;
        }
        let i = self.chain.iter().position(|l| l.id == id)?;
        match &self.chain.get(i + 1)?.content {
            LayerContent::Shape(n) => Some(n),
            _ => None,
        }
    }
}

pub(super) fn layer_variant<'s>(srcs: &[&'s Layer], ops: Vec<Op>, overlay: Option<Color>, copies: &copy::CopyMap) -> LayerVariant<'s> {
    // fork(vector-effects): Repeat along a path follows the guide shape (the top one unless chosen), which only
    // guides; Blend blends each shape into the next one up (UPSTREAM.md › More live vector effects).
    let shown: Vec<&Layer> = srcs.iter().copied().filter(|l| l.visible && matches!(l.content, LayerContent::Shape(_))).collect();
    let guide_id = ops
        .iter()
        .filter_map(|op| if let Op::More(fx) = op { more::along_path(fx) } else { None })
        .next()
        .and_then(|r| shown.iter().find(|l| l.id.0 == r.guide).or_else(|| shown.last()).map(|l| l.id));
    let guide_id = guide_id.filter(|_| shown.len() > 1);
    let guide_pd = guide_id
        .and_then(|g| shown.iter().find(|l| l.id == g))
        .and_then(|l| if let LayerContent::Shape(sh) = &l.content { Some(path_data(&sh.path)) } else { None });
    let blends = ops.iter().any(|op| matches!(op, Op::More(more::Fx::Blend(_))));
    // fork(vector-effects): Blend along a spine: the chosen shape bends the steps and only guides.
    let spine_id = ops
        .iter()
        .find_map(|op| if let Op::More(fx) = op { more::blend_spine(fx) } else { None })
        .and_then(|id| shown.iter().find(|l| l.id.0 == id && Some(l.id) != guide_id).map(|l| l.id))
        .filter(|_| shown.len() > 2);
    let spine_pd = spine_id
        .and_then(|g| shown.iter().find(|l| l.id == g))
        .and_then(|l| if let LayerContent::Shape(sh) = &l.content { Some(path_data(&sh.path)) } else { None });
    let chain: Vec<&Layer> = shown.iter().copied().filter(|l| Some(l.id) != guide_id && Some(l.id) != spine_id).collect();
    // fork(vector-effects): Trim Path with "each path on its own" off runs over all the shapes one after another:
    // where each one starts in that run, measured where the Trim stage gets them (UPSTREAM.md ›
    // Vector Effects test notes).
    let trim_at = ops.iter().position(|op| matches!(op, Op::More(more::Fx::Trim(t)) if !t.individually));
    let mut runs: Vec<(LayerId, f64)> = Vec::new();
    let mut run_total = 0.0;
    if let Some(k) = trim_at
        && chain.len() > 1
    {
        for l in &chain {
            if let LayerContent::Shape(sh) = &l.content {
                let upto: Vec<Op> = shape::own_ops(l).into_iter().chain(ops.get(..k).unwrap_or_default().iter().cloned()).collect();
                let (g, _) = geometry(sh, &upto, Ctx { guide: guide_pd.as_ref(), spine: None, next: None, trim: None, copies: Some(copies) });
                runs.push((l.id, run_total));
                run_total += g.iter().map(more::path_length).sum::<f64>();
            }
        }
    }
    LayerVariant { ops, overlay, guide_id, guide_pd, spine_id, spine_pd, blends, chain, trim_at, runs, run_total }
}

/// Vector Stroke effects of Vector layer `v` on top of it, round `covered`, each with its own
/// mask times the overall Effects mask `o_mask` (UPSTREAM.md › Effect masks on Vector layers).
#[allow(clippy::too_many_arguments)]
pub(super) fn add_strokes<'a>(
    doc: &mut Document,
    snapshot: &Document,
    v: &'a Layer,
    native_staged: &[(&'a SmartFilter, photocraft_doc::Effect, f32, BlendMode)],
    o_mask: Option<&'a LayerMask>,
    mask_set: &mut masks::Masks<'a>,
    covered: &[PathData],
    keep_generated: &mut Vec<LayerId>,
) {
    for (f, fx, opacity, _) in native_staged {
        let photocraft_doc::Effect::Stroke(st) = fx else { continue };
        let factors: Vec<masks::Factor> =
            crate::fx_layer_cmds::layer_stage_mask(v, f).map(|m| (m, false)).into_iter().chain(o_mask.map(|o| (o, false))).collect();
        let shown = mask_set.product(&factors);
        if shown.nowhere() {
            continue;
        }
        let Some(mut shape) = crate::cmd::hr_vector_native::stroke_shape(covered, st, *opacity) else { continue };
        refresh_shape(snapshot, &mut shape);
        let Some(top) = doc.layer(v.id).and_then(|l| l.children()).and_then(|c| c.last()).map(|l| l.id) else { continue };
        let mut g = crate::cmd::hr_vector_native::stroke_layer(shape, st.common.blend);
        g.xmp = Some(generated_marker(v.id, 1.0));
        g.mask = shown.mask();
        keep_generated.push(doc.insert_above(Some(top), g));
    }
}

/// fork(vector-effects): whether drawn shape `src` has pixel effects (blur, shadow…) that show: its results then
/// share one run of them ([`finish_held`]).
pub(crate) fn has_pixel_effects(src: &Layer) -> bool {
    src.effects.enabled
        && (src.effects.items.iter().any(photocraft_doc::Effect::enabled)
            || src
                .effects
                .live
                .as_deref()
                .is_some_and(|sm| sm.filters_enabled && sm.smart_filters.iter().any(|f| f.visible && !photocraft_doc::is_vector_filter(f))))
}

/// Put result `g` above `below` now, or hold it for [`finish_held`].
pub(super) fn place(doc: &mut Document, below: &mut LayerId, held: &mut Option<Vec<Layer>>, keep: &mut Vec<LayerId>, g: Layer) {
    match held {
        Some(h) => h.push(g),
        None => {
            *below = doc.insert_above(Some(*below), g);
            keep.push(*below);
        }
    }
}

/// fork(vector-effects): the results of shape `src` (which has pixel effects) go in, above `below`. One result
/// keeps the shape's effects itself; several (Repeat, Symmetry, an effect mask's split) go in one
/// generated group that carries the shape's pixel effects, so a blur or shadow runs once on all of
/// them together, as in Vector, instead of once per copy (UPSTREAM.md › Effects work the same
/// everywhere).
pub(super) fn finish_held(doc: &mut Document, src: &Layer, fill: f32, below: LayerId, results: Vec<Layer>, keep: &mut Vec<LayerId>) {
    if results.len() <= 1 {
        let mut below = below;
        for g in results {
            below = doc.insert_above(Some(below), g);
            keep.push(below);
        }
        return;
    }
    let children: Vec<Layer> = results
        .into_iter()
        .rev() // a group lists its children top first
        .map(|mut g| {
            g.effects = photocraft_doc::Effects::default();
            g.opacity = 1.0;
            g.blend = photocraft_color::BlendMode::Normal;
            g
        })
        .collect();
    let mut group = Layer::group(format!("{} (Effects)", src.name), children);
    group.effects = src.effects.clone();
    group.opacity = src.opacity;
    group.blend = if src.blend == photocraft_color::BlendMode::PassThrough { photocraft_color::BlendMode::Normal } else { src.blend };
    group.xmp = Some(generated_marker(src.id, fill));
    shape::strip_vector(&mut group);
    let ids: Vec<LayerId> = std::iter::once(&group).chain(group.children().unwrap_or_default()).map(|l| l.id).collect();
    doc.insert_above(Some(below), group);
    keep.extend(ids);
}

/// The name a generated layer keeps once Apply makes it the user's: its source's name, without
/// the suffix it was generated with (" (Effect)", " (Copy)", " (Blend)", " (Original)", and the
/// " (Effects)" of a group sharing a shape's pixel effects).
pub(crate) fn baked_name(name: &str) -> String {
    const SUFFIXES: [&str; 5] = [" (Effects)", " (Effect)", " (Copy)", " (Blend)", " (Original)"];
    let mut n = name;
    while let Some(rest) = SUFFIXES.iter().find_map(|s| n.strip_suffix(s)) {
        n = rest;
    }
    n.to_string()
}

/// A generated copy of source shape `src` as drawn, without its vector effects, showing through
/// `mask`: where effects are masked away.
pub(super) fn original_copy(src: &Layer, fill: f32, mask: Option<LayerMask>) -> Layer {
    let mut g = src.duplicate();
    shape::strip_vector(&mut g);
    g.xmp = Some(generated_marker(src.id, fill));
    g.fill_opacity = fill;
    g.name = format!("{} (Original)", src.name);
    g.mask = mask;
    g
}

/// Brings every Vector layer's generated shapes up to date with its vector effects and sources,
/// and gives shapes outside such layers their Fill back. Cheap when nothing uses them.
pub fn refresh(doc: &mut Document) {
    // fork(vector-effects): Stroke and Color Overlay on a Vector layer are drawn as vectors (UPSTREAM.md ›
    // Vector-native effects).
    let natives = crate::cmd::hr_vector_native::mark(doc);
    let Some(legacy) = needs_refresh(doc, natives) else { return };
    if legacy {
        migrate(doc);
    }
    let vectors = vector_layers(doc);
    let snapshot = doc.clone();
    let remembered = remembered_fills(&snapshot);
    let mut live_sources: Vec<LayerId> = Vec::new();
    let mut keep_generated: Vec<LayerId> = Vec::new();
    for (vid, ops) in &vectors {
        let Some(v) = snapshot.layer(*vid) else { continue };
        let srcs = sources(v);
        live_sources.extend(srcs.iter().map(|l| l.id));
        // fork(vector-effects): Copy Shape's picked shapes, read now; a change to them regenerates.
        let copies = copy::map_for(&snapshot, ops, &srcs);
        let sides = crate::cmd::hr_vector_extrude::stages(&snapshot, v);
        let key = layer_key(v, ops, &srcs, &copies, &remembered, &sides);
        // A source whose Fill was changed by hand shows again: regenerate (with that Fill).
        let fresh = v.xmp.as_deref().and_then(|x| attr(x, KEY)).is_some_and(|k| k == key) && srcs.iter().all(|l| l.fill_opacity == HIDDEN);
        if fresh {
            keep_existing(v, &mut keep_generated);
            continue;
        }
        regenerate(doc, &LayerRun::new(&snapshot, &remembered, v, srcs, copies, sides), &mut keep_generated);
        if let Some(l) = doc.layer_mut(*vid) {
            let x = l.xmp.as_deref().unwrap_or_default().to_string();
            l.xmp = Some(Arc::from(with_attr(&x, KEY, Some(&key))));
        }
    }
    tidy_outside(doc, &vectors, &live_sources, &keep_generated);
}

/// Whether [`refresh`] has anything to do (`None` when not), and whether the document still has
/// settings from before the Effects list to migrate first.
fn needs_refresh(doc: &Document, natives: bool) -> Option<bool> {
    let rows = doc.walk();
    let legacy = rows.iter().any(|(_, _, l)| l.xmp.as_deref().is_some_and(|x| x.contains(FX)));
    let any = legacy
        || natives
        || rows.iter().any(|(_, _, l)| {
            l.xmp.as_deref().is_some_and(|x| x.contains(OF))
                || has_vector_stages(l)
                || (l.fill_opacity == HIDDEN && matches!(l.content, LayerContent::Shape(_)))
        });
    any.then_some(legacy)
}

/// The Vector layers whose effects draw something, with their vector effects.
fn vector_layers(doc: &Document) -> Vec<(LayerId, Vec<Op>)> {
    doc.walk()
        .into_iter()
        .filter(|(_, _, l)| crate::hr_vector_layer::is_vector_layer(l))
        // fork(vector-effects): or a shape in it has vector effects of its own (UPSTREAM.md › Vector Effects test notes).
        .map(|(_, _, l)| (l.id, ops_of(l), !crate::cmd::hr_vector_native::effects_of(l).is_empty() || !crate::cmd::hr_vector_extrude::stages(doc, l).is_empty() || shape::any_own(l)))
        .filter(|(_, ops, native)| *native || ops.iter().any(Op::does_something))
        .map(|(id, ops, _)| (id, ops))
        .collect()
}

/// What Vector layer `v`'s results depend on, as text: equal keys need no regeneration.
fn layer_key(v: &Layer, ops: &[Op], srcs: &[&Layer], copies: &copy::CopyMap, remembered: &HashMap<u64, f32>, sides: &[SideStage]) -> String {
    let native_fx = crate::cmd::hr_vector_native::effects_of(v);
    key_of(ops, &masks::key(v, srcs), srcs, remembered) + &format!("{:016x}", {
        let mut h = DefaultHasher::new();
        format!("{native_fx:?}").hash(&mut h);
        let mut picked: Vec<_> = copies.iter().collect();
        picked.sort_by_key(|(k, _)| **k);
        format!("{picked:?}").hash(&mut h);
        // fork(vector-effects): Extrude's settings, light and point, and its place among the Strokes (UPSTREAM.md › Extrude).
        if !sides.is_empty() {
            format!("{:?}", sides.iter().map(|(_, s, sweep)| (s, sweep)).collect::<Vec<_>>()).hash(&mut h);
            let list = v.effects.live.as_deref().map(|sm| sm.smart_filters.as_slice()).unwrap_or_default();
            list.iter().filter(|f| f.visible && photocraft_doc::is_vector_filter(f)).for_each(|f| f.command.hash(&mut h));
        }
        h.finish()
    })
}

/// Keeps every generated layer (a generated group too, `finish_held`) inside up-to-date Vector layer `v`.
fn keep_existing(v: &Layer, keep: &mut Vec<LayerId>) {
    fn gen_ids(layers: &[Layer], out: &mut Vec<LayerId>) {
        for l in layers {
            if is_generated(l) {
                out.push(l.id); // fork(vector-effects): a generated group too (finish_held)
            }
            if let Some(c) = l.children() {
                gen_ids(c, out);
            }
        }
    }
    if let Some(c) = v.children() {
        gen_ids(c, keep);
    }
}

/// A Vector layer's pixel-drawn Stroke / Color Overlay effects, with their stage, opacity and blend.
type NativeStage<'s> = (&'s SmartFilter, photocraft_doc::Effect, f32, BlendMode);

/// An Extrude drawn as shapes: its stage, settings and sweep (`hr_vector_extrude::stages`).
type SideStage<'s> = (&'s SmartFilter, photocraft_algo::hr_looks::extrude::Settings, photocraft_algo::hr_looks::extrude::Sweep);

/// What regenerating one Vector layer reads, all from the document as it was before the refresh.
struct LayerRun<'s> {
    snapshot: &'s Document,
    remembered: &'s HashMap<u64, f32>,
    v: &'s Layer,
    srcs: Vec<&'s Layer>,
    copies: copy::CopyMap,
    /// The overall Effects mask.
    o_mask: Option<&'s LayerMask>,
    stages: Vec<(&'s SmartFilter, Op)>,
    native_staged: Vec<NativeStage<'s>>,
    sides: Vec<SideStage<'s>>,
    /// The layer's effects that have their own mask (each one switches on or off per area).
    layer_sw: Vec<(&'s SmartFilter, &'s LayerMask)>,
}

impl<'s> LayerRun<'s> {
    fn new(snapshot: &'s Document, remembered: &'s HashMap<u64, f32>, v: &'s Layer, srcs: Vec<&'s Layer>, copies: copy::CopyMap, sides: Vec<SideStage<'s>>) -> Self {
        // fork(masks, vector-effects): every effect's own mask, and the overall Effects mask, as for pixel effects
        // (UPSTREAM.md › Effect masks on Vector layers; hr_vector_fx_masks).
        let o_mask = v.effects.live.as_deref().and_then(crate::fx_layer_cmds::effects_mask);
        let stages = staged_ops(v);
        let native_staged = crate::cmd::hr_vector_native::staged_effects_of(v);
        let layer_sw = masks::switches(
            v,
            stages.iter().map(|(f, _)| *f).chain(native_staged.iter().filter(|(_, fx, _, _)| matches!(fx, photocraft_doc::Effect::ColorOverlay { .. })).map(|(f, ..)| *f)),
            masks::MAX_SWITCHES,
        );
        LayerRun { snapshot, remembered, v, srcs, copies, o_mask, stages, native_staged, sides, layer_sw }
    }

    /// What the layer's own effects do when the masked ones in `lb` are off where a piece is.
    fn variant(&self, lb: u32) -> LayerVariant<'s> {
        let ops: Vec<Op> = self.stages.iter().filter(|(f, _)| !masks::off(&self.layer_sw, lb, f)).map(|(_, op)| op.clone()).collect();
        let fx: Vec<_> = self.native_staged.iter().filter(|(f, ..)| !masks::off(&self.layer_sw, lb, f)).map(|(_, fx, o, b)| (fx.clone(), *o, *b)).collect();
        layer_variant(&self.srcs, ops, crate::cmd::hr_vector_native::overlay(&fx), &self.copies)
    }
}

/// What regenerating one Vector layer builds up as it goes through its shapes.
struct LayerOut<'s> {
    mask_set: masks::Masks<'s>,
    variants: HashMap<u32, LayerVariant<'s>>,
    made: usize,
    /// What the layer shows, for a vector Stroke effect round it.
    covered: Vec<PathData>,
    /// The same with its colours, for an Extrude (filled only when there is one).
    fronts: Vec<crate::cmd::hr_vector_extrude::Front>,
}

/// Shape `sh` shows: adds it to what effects round the whole layer go round ([`LayerOut`]'s
/// `covered`, and `fronts` when the layer is `extruded`).
fn shows(sh: &ShapeLayer, covered: &mut Vec<PathData>, fronts: &mut Vec<crate::cmd::hr_vector_extrude::Front>, extruded: bool) {
    covered.extend(crate::cmd::hr_vector_native::covered(sh, &path_data(&sh.path)));
    if extruded {
        fronts.extend(crate::cmd::hr_vector_extrude::fronts(sh));
    }
}

/// Replaces Vector layer `run.v`'s generated shapes with new ones.
fn regenerate<'s>(doc: &mut Document, run: &LayerRun<'s>, keep: &mut Vec<LayerId>) {
    let (snapshot, v) = (run.snapshot, run.v);
    // Drop the old results.
    let old: Vec<LayerId> =
        snapshot.walk().into_iter().filter(|(_, _, l)| is_generated(l) && crate::hr_vector_layer::owner(snapshot, l.id) == Some(v.id)).map(|(_, _, l)| l.id).collect();
    for id in old {
        doc.remove(id);
    }
    let mut out = LayerOut { mask_set: masks::Masks::new(snapshot.bounds()), variants: HashMap::new(), made: 0, covered: Vec::new(), fronts: Vec::new() };
    for src in &run.srcs {
        if src.visible && matches!(src.content, LayerContent::Shape(_)) {
            generate_source(doc, run, &mut out, src, keep);
        }
    }
    for src in &run.srcs {
        if let Some(l) = doc.layer_mut(src.id) {
            l.fill_opacity = HIDDEN;
        }
    }
    // fork(vector-effects): vector Stroke effects on top of the layer (UPSTREAM.md › Vector-native effects).
    // In list order, so a Stroke under an Extrude gets depth and one above it goes round the depth.
    for f in v.effects.live.as_deref().map(|sm| sm.smart_filters.as_slice()).unwrap_or_default() {
        if let Some((_, s, sweep)) = run.sides.iter().find(|(g, ..)| std::ptr::eq(*g, f)) {
            add_sides(doc, run, &mut out, (f, s, sweep), keep);
        } else if let Some(one) = run.native_staged.iter().find(|(g, ..)| std::ptr::eq(*g, f)) {
            add_strokes(doc, snapshot, v, std::slice::from_ref(one), run.o_mask, &mut out.mask_set, &out.covered, keep);
            if let (photocraft_doc::Effect::Stroke(st), false) = (&one.1, run.sides.is_empty())
                && let Some(ring) = crate::cmd::hr_vector_native::stroke_shape(&out.covered, st, one.2)
            {
                out.fronts.extend(crate::cmd::hr_vector_extrude::fronts(&ring));
            }
        }
    }
}

/// The sides of Extrude stage `f` at the bottom of the layer, under its shapes (UPSTREAM.md › Extrude).
fn add_sides<'s>(
    doc: &mut Document,
    run: &LayerRun<'s>,
    out: &mut LayerOut<'s>,
    (f, s, sweep): (&'s SmartFilter, &photocraft_algo::hr_looks::extrude::Settings, &photocraft_algo::hr_looks::extrude::Sweep),
    keep: &mut Vec<LayerId>,
) {
    let factors: Vec<masks::Factor> =
        crate::fx_layer_cmds::layer_stage_mask(run.v, f).map(|m| (m, false)).into_iter().chain(run.o_mask.map(|o| (o, false))).collect();
    let shown = out.mask_set.product(&factors);
    if shown.nowhere() {
        return;
    }
    let Some(sides) = crate::cmd::hr_vector_extrude::sides(run.snapshot, &out.fronts, s, sweep) else { return };
    let Some(bottom) = doc.layer(run.v.id).and_then(|l| l.children()).and_then(|c| c.first()).map(|l| l.id) else { return };
    let g = crate::cmd::hr_vector_extrude::group(run.v.id, sides.shapes, shown.mask());
    keep.extend(std::iter::once(&g).chain(g.children().unwrap_or_default()).map(|l| l.id));
    doc.insert_below(Some(bottom), g);
    out.covered.push(sides.area);
}

/// The results of visible source shape `src`, right above it.
fn generate_source<'s>(doc: &mut Document, run: &LayerRun<'s>, out: &mut LayerOut<'s>, src: &'s Layer, keep: &mut Vec<LayerId>) {
    let LayerContent::Shape(sh) = &src.content else { return };
    let fill = own_fill(src, run.remembered);
    let mut below = src.id;
    // fork(vector-effects): results held back to share the shape's pixel effects (see `finish_held`).
    let mut held: Option<Vec<Layer>> = has_pixel_effects(src).then(Vec::new);
    // Where the overall Effects mask hides the effects, the drawn shape shows as it is.
    if let Some(o) = run.o_mask {
        let shown = out.mask_set.product(&[(o, true)]);
        if !shown.nowhere() {
            place(doc, &mut below, &mut held, keep, original_copy(src, fill, shown.mask()));
        }
    }
    let layer_sw = &run.layer_sw;
    let layer_bits = (1u32 << layer_sw.len()) - 1;
    let own_stages = shape::staged_own_ops(src);
    let own_sw = masks::switches(src, own_stages.iter().map(|(f, _)| *f), masks::MAX_SWITCHES.saturating_sub(layer_sw.len()));
    for bits in 0..(1u32 << (layer_sw.len() + own_sw.len())) {
        let (lb, ob) = (bits & layer_bits, bits >> layer_sw.len());
        let factors: Vec<masks::Factor> = masks::factors(layer_sw, lb).chain(masks::factors(&own_sw, ob)).chain(run.o_mask.map(|o| (o, false))).collect();
        let shown = out.mask_set.product(&factors);
        if shown.nowhere() {
            continue;
        }
        let lv = out.variants.entry(lb).or_insert_with(|| run.variant(lb));
        if Some(src.id) == lv.guide_id || Some(src.id) == lv.spine_id {
            continue;
        }
        // fork(vector-effects): the shape's own vector effects run first, then the layer's.
        let own: Vec<Op> = own_stages.iter().filter(|(f, _)| !masks::off(&own_sw, ob, f)).map(|(_, op)| op.clone()).collect();
        if own.is_empty() && lv.ops.is_empty() && lv.overlay.is_none() {
            // Every effect is masked away here: the drawn shape as it is.
            if fill > 0.0 {
                shows(sh, &mut out.covered, &mut out.fronts, !run.sides.is_empty());
            }
            place(doc, &mut below, &mut held, keep, original_copy(src, fill, shown.mask()));
            continue;
        }
        let next = lv.next_after(src.id);
        let all_ops: Vec<Op> = own.iter().cloned().chain(lv.ops.iter().cloned()).collect();
        let trim = lv.trim_at.zip(lv.runs.iter().find(|(id, _)| *id == src.id)).map(|(k, (_, before))| (k + own.len(), *before, lv.run_total));
        let ctx = Ctx { guide: lv.guide_pd.as_ref(), spine: lv.spine_pd.as_ref(), next, trim, copies: Some(&run.copies) };
        let mask = shown.mask();
        for (i, (path, look)) in pieces(sh, &all_ops, ctx).into_iter().enumerate() {
            if out.made >= MAX_GENERATED {
                break;
            }
            let blended = look.is_some() && lv.blends;
            let Some(shape) = result_shape(run.snapshot, sh, path, look, lv.overlay) else { continue };
            if fill > 0.0 {
                shows(&shape, &mut out.covered, &mut out.fronts, !run.sides.is_empty());
            }
            let mut g = src.duplicate();
            shape::strip_vector(&mut g);
            g.content = LayerContent::Shape(shape);
            g.xmp = Some(generated_marker(src.id, fill));
            g.fill_opacity = fill;
            g.name = format!("{} ({})", src.name, if blended { "Blend" } else if i == 0 { "Effect" } else { "Copy" });
            g.mask = mask.clone();
            place(doc, &mut below, &mut held, keep, g);
            out.made += 1;
        }
    }
    // fork(vector-effects): the shape's pixel effects run once on all its results together (UPSTREAM.md ›
    // Effects work the same everywhere).
    if let Some(results) = held.take() {
        finish_held(doc, src, fill, below, results, keep);
    }
}

/// Source shape `sh` drawn along `path`, with a piece's own look and the Color Overlay; `None`
/// when the result can't be drawn.
fn result_shape(snapshot: &Document, sh: &ShapeLayer, path: photocraft_doc::Path, look: Option<Look>, overlay: Option<Color>) -> Option<ShapeLayer> {
    let mut shape = ShapeLayer { path, live: None, cache: None, psd_raw: None, ..sh.clone() };
    if let Some((fill, stroke)) = look {
        shape.fill = fill;
        shape.stroke = stroke;
    }
    crate::cmd::hr_width_cmds::carry(&mut shape, &sh.path); // fork(vector-tools): UPSTREAM.md › Width tool
    if let Some(c) = overlay {
        crate::cmd::hr_vector_native::recolour(&mut shape, c);
    }
    if photocraft_vector::flatten::validate_shape(&shape.path, shape.stroke.as_ref()).is_err() {
        return None;
    }
    refresh_shape(snapshot, &mut shape);
    Some(shape)
}

/// Outside a layer with an active effect: shapes get their Fill back, stray results go, and a
/// Vector layer whose effects all went forgets its key, so adding one regenerates.
fn tidy_outside(doc: &mut Document, vectors: &[(LayerId, Vec<Op>)], live_sources: &[LayerId], keep_generated: &[LayerId]) {
    let remembered = remembered_fills(doc);
    let rows: Vec<(LayerId, bool, f32)> = doc.walk().into_iter().map(|(_, _, l)| (l.id, is_generated(l), l.fill_opacity)).collect();
    for (id, generated, fill) in rows {
        if generated && !keep_generated.contains(&id) {
            doc.remove(id);
        } else if !generated && fill == HIDDEN && !live_sources.contains(&id)
            && let Some(l) = doc.layer_mut(id)
        {
            l.fill_opacity = remembered.get(&id.0).copied().unwrap_or(1.0);
        }
    }
    let stale: Vec<LayerId> = doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| !vectors.iter().any(|(v, _)| *v == l.id) && l.xmp.as_deref().is_some_and(|x| x.contains(KEY)))
        .map(|(_, _, l)| l.id)
        .collect();
    for id in stale {
        if let Some(l) = doc.layer_mut(id) {
            let x = l.xmp.as_deref().unwrap_or_default().to_string();
            l.xmp = Some(Arc::from(with_attr(&x, KEY, None)));
        }
    }
}
