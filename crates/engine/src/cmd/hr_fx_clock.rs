//! fork(pixel-effects, animation): effects that move by themselves (UPSTREAM.md › Camera and retro effects).
//! Film Grain, Glitch, VHS, Text Art and Fractal Noise with Animate on draw a new picture every frame: before a
//! frame renders, each such stage gets the frame number as `__hrFrame` (a stage key, so it is not
//! keyframed or shown), and the layers whose stages changed re-render with the other animated ones.

use photocraft_doc::{Document, Layer, LayerId};
use serde_json::{Value, json};

use crate::hr_looks_cmds::ANIMATED;

/// Write the current frame into every animating stage; the layers that changed.
pub(crate) fn stamp(doc: &mut Document) -> Vec<LayerId> {
    let Some(frame) = doc.timeline.as_ref().map(|t| t.current) else { return Vec::new() };
    let frame = frame.max(0) as f64;
    let mut changed = Vec::new();
    walk(&mut doc.layers, frame, &mut changed, 0);
    changed
}

fn walk(layers: &mut [Layer], frame: f64, changed: &mut Vec<LayerId>, depth: usize) {
    if depth > 64 {
        return;
    }
    for l in layers {
        if let Some(ch) = l.children_mut() {
            walk(ch, frame, changed, depth + 1);
        }
        let id = l.id;
        let Some(sm) = l.filter_stack_mut() else { continue };
        let mut any = false;
        for f in &mut sm.smart_filters {
            let own = ANIMATED.contains(&f.command.as_str()) && f.params.get("animate").and_then(Value::as_bool) == Some(true);
            // fork(pixel-effects): Fractal Noise moves only with Animate on too (UPSTREAM.md › Fractal Noise)
            if !own && !crate::hr_noise_cmds::animates(&f.command, &f.params) {
                continue;
            }
            let Some(o) = f.params.as_object_mut() else { continue };
            if o.get("__hrFrame").and_then(Value::as_f64) != Some(frame) {
                o.insert("__hrFrame".into(), json!(frame));
                any = true;
            }
        }
        if any && !changed.contains(&id) {
            changed.push(id);
        }
    }
}
