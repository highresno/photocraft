//! fork(smart-objects-io): files made while the app could animate open as still pictures of the
//! frame they were saved on (UPSTREAM.md › No animation). No drawing, painted video frame or mask
//! is dropped:
//! - a layer drawn per frame is a group of drawings: it becomes an ordinary group, each drawing a
//!   layer in it with its own mask, and only the drawing that showed is visible;
//! - a video layer becomes a pixel layer of the frame that showed; other painted frames are hidden
//!   layers in a hidden group under it;
//! - the masks of other frames are turned into channels as the file is read (`photocraft-format`);
//! - keyframes go: the layers already hold the values of the frame that showed.

use photocraft_raster::Surface;
use serde_json::{Value, json};

use crate::hr_pose::{attr, remove_attr};
use crate::{Document, Layer, LayerContent, VideoData, VideoSource};

const KIND: &str = "hrphoto:layerType";
const CELL: &str = "hrphoto:cell";
const MAX_DEPTH: usize = 64;

/// Make `doc` a still picture.
pub fn make_still(doc: &mut Document) {
    let frame = doc.timeline.take().map(|t| t.current);
    stills(&mut doc.layers, frame, 0);
}

fn stills(layers: &mut Vec<Layer>, frame: Option<usize>, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    let mut i = 0;
    while let Some(l) = layers.get_mut(i) {
        if l.is_group() && attr(l, KIND) == Some("frames") {
            drawings(l, frame);
        }
        settle_effects(l);
        if let Some(ch) = l.children_mut() {
            stills(ch, frame, depth + 1);
        }
        let painted = l.video.take().map(|v| painted_frames(v, frame.unwrap_or(0))).unwrap_or_default();
        if !painted.is_empty() {
            let mut g = Layer::group(format!("{} Frames", l.name), painted);
            g.visible = false;
            g.clipped = l.clipped; // a clipped layer keeps its base
            layers.insert(i, g);
            i += 1;
        }
        i += 1;
    }
}

/// A drawing's first frame and length.
fn cell(l: &Layer) -> Option<(usize, usize)> {
    let (a, b) = attr(l, CELL)?.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

fn drawings(group: &mut Layer, frame: Option<usize>) {
    remove_attr(group, KIND);
    remove_attr(group, "hrphoto:newDrawing");
    // The group showed the mask of the drawing at the playhead; each drawing kept its own, off.
    let on = group.mask.take().is_none_or(|m| m.enabled);
    for d in group.children_mut().into_iter().flatten() {
        let Some((start, len)) = cell(d) else { continue };
        // Neighbouring drawings could be saved showing faintly.
        d.visible = match frame {
            Some(f) => f >= start && f - start < len.max(1),
            None => d.visible && d.opacity == 1.0,
        };
        d.opacity = 1.0;
        if let Some(m) = &mut d.mask {
            m.enabled = on;
        }
        remove_attr(d, CELL);
    }
}

/// The frames of `v` someone painted on, as layers, but the one shown at `frame` (that is the
/// layer's own picture). Footage nobody changed is left out.
fn painted_frames(v: VideoData, frame: usize) -> Vec<Layer> {
    let shown = v.show_altered.then(|| frame.min(v.frames.len().saturating_sub(1)));
    // Footage read from its file as needed left the frames nobody painted empty.
    let streamed = v.frames.iter().any(|s| s.tile_count() == 0);
    let painted = |i: usize, s: &Surface| match (&v.original_frames, &v.source) {
        (Some(o), _) => o.get(i).is_none_or(|o| o.changed_rect(s).is_none_or(|r| !r.is_empty())),
        (None, VideoSource::Blank) => true,
        (None, VideoSource::File { .. }) => streamed,
    };
    v.frames
        .iter()
        .enumerate()
        .filter(|(i, s)| Some(*i) != shown && s.tile_count() > 0 && painted(*i, s))
        .map(|(i, s)| Layer::new(format!("Frame {}", i + 1), LayerContent::Raster(s.clone())))
        .collect()
}

/// Effects that moved by themselves (Animate) stand still where they were.
fn settle_effects(l: &mut Layer) {
    let Some(sm) = l.filter_stack_mut() else { return };
    for f in &mut sm.smart_filters {
        let Some(o) = f.params.as_object_mut() else { continue };
        let frame = o.remove("__hrFrame").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let speed = o.remove("animationSpeed").and_then(|v| v.as_f64());
        let turn = o.remove("evolutionSpeed").and_then(|v| v.as_f64());
        let Some(Value::Bool(moves)) = o.remove("animate") else { continue };
        if f.command == "filter.render.hrFractalNoise" {
            o.remove("drift");
            o.remove("driftAngle");
            if moves {
                let at = o.get("evolution").and_then(Value::as_f64).unwrap_or(0.0);
                o.insert("evolution".into(), json!(at + turn.unwrap_or(4.0) * frame));
            }
        } else if moves {
            let step = (frame * speed.unwrap_or(100.0).clamp(0.0, 100.0) / 100.0).floor();
            let seed = o.get("seed").and_then(Value::as_f64).unwrap_or(1.0);
            o.insert("seed".into(), json!((seed + step * 7919.0) % 1_000_000.0));
        }
    }
}

/// The masks of a layer that had one per frame, as channels: every one but the mask it shows.
pub fn mask_channels(layer: &str, shown: Option<&Surface>, masks: impl IntoIterator<Item = Surface>) -> Vec<crate::AlphaChannel> {
    let same = |a: &Surface, b: &Surface| a.changed_rect(b).is_some_and(|r| r.is_empty());
    let mut out: Vec<crate::AlphaChannel> = Vec::new();
    for m in masks {
        if shown.is_some_and(|s| same(s, &m)) || out.iter().any(|c| same(&c.surface, &m)) {
            continue;
        }
        out.push(crate::AlphaChannel::new(format!("{layer} Mask {}", out.len() + 1), m));
    }
    out
}

#[cfg(test)]
#[path = "hr_still/tests.rs"]
mod tests;
