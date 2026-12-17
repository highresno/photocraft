//! fork(live-effects): which layers an Adjustment Layer works on (UPSTREAM.md › Adjustment Layers
//! replace what is below).
//!
//! - Clipped to a layer, it works on that clipping group only (the base and the layers clipped
//!   to it under the Adjustment Layer), as Photoshop's clipped adjustment layers do: a blur no
//!   longer pulls the background or the neighbours into the base's shape.
//! - In a Pass Through group it reaches the layers under the group too, as everything else in a
//!   pass-through group does; in a Normal (isolated) group only the group's own layers. An
//!   artboard paints its background under its layers.
//!
//! The list returned is what the compositor has under the Adjustment Layer at that point, so the
//! render and the picture it replaces are the same picture.

use photocraft_color::{BlendMode, Color, ColorMode};
use photocraft_doc::{Document, Fill, Layer, LayerContent, LayerId, SmartContentsId};

/// A stable id for the artboard background stand-in, so comparing two lists finds it unchanged.
const BOARD_BACKGROUND: LayerId = LayerId(u64::MAX - 7);

/// The sibling lists from the root down to the Adjustment Layer with `contents`, each with the
/// index of the layer the path goes through.
fn path<'d>(layers: &'d [Layer], contents: SmartContentsId, out: &mut Vec<(&'d [Layer], usize)>) -> bool {
    for (i, l) in layers.iter().enumerate() {
        if let LayerContent::Smart(sm) = &l.content
            && sm.contents_id == contents
            && super::is_effect(sm)
        {
            out.push((layers, i));
            return true;
        }
        if let Some(ch) = l.children() {
            out.push((layers, i));
            if path(ch, contents, out) {
                return true;
            }
            out.pop();
        }
    }
    false
}

/// Whether group `g`'s children composite straight into the picture below it (the compositor's
/// pass-through branch, `compose::composite_layer_plain`), given whether layers are clipped to it.
fn passes_through(g: &Layer, has_clipped: bool, mode: ColorMode) -> bool {
    let LayerContent::Group(grp) = &g.content else { return false };
    let clip_base_adjusts = has_clipped && grp.children.iter().any(|c| c.visible && matches!(c.content, LayerContent::Adjustment(_)));
    g.frame.is_none()
        && g.blend == BlendMode::PassThrough
        && g.drawn_fill() >= 1.0
        && !photocraft_compose::effects::has_effects(g)
        && !clip_base_adjusts
        && !g.live_group()
        && !photocraft_compose::blend_if_active(g, mode)
}

/// Whether layers above index `i` of `siblings` are clipped to it.
fn has_clipped(siblings: &[Layer], i: usize) -> bool {
    siblings.get(i + 1).is_some_and(|n| n.clipped) && siblings.get(i).is_some_and(|l| !l.clipped)
}

/// An artboard's background as a fill layer under its contents.
fn board_background(g: &Layer) -> Option<Layer> {
    let [r, gr, b, a] = g.artboard()?.background.rgba()?;
    let mut l = Layer::new("Artboard background", LayerContent::Fill(Fill::Solid(Color { mode: ColorMode::Rgb, c: [r, gr, b, 0.0], alpha: 1.0 })));
    l.id = BOARD_BACKGROUND;
    l.opacity = a.clamp(0.0, 1.0);
    Some(l)
}

/// The layers the Adjustment Layer with `contents` works on, bottom to top.
pub(super) fn below(doc: &Document, contents: SmartContentsId) -> Vec<Layer> {
    let mut chain = Vec::new();
    if !path(&doc.layers, contents, &mut chain) {
        return Vec::new();
    }
    let Some(&(siblings, i)) = chain.last() else { return Vec::new() };
    let Some(me) = siblings.get(i) else { return Vec::new() };
    if me.clipped {
        // The clipping group under it: its base, drawn as the compositor draws a base before
        // clipping (its own pixels at full strength), and the layers clipped to it so far.
        let Some(base) = siblings[..i].iter().rposition(|l| !l.clipped) else { return Vec::new() };
        let mut out: Vec<Layer> = siblings[base..i].to_vec();
        if let Some(b) = out.first_mut() {
            b.opacity = 1.0;
            b.fill_opacity = 1.0;
            b.blend = BlendMode::Normal;
            b.mask = None;
            b.vector_mask = None;
        }
        return out;
    }
    let mut out: Vec<Layer> = siblings[..i].to_vec();
    // Up through the groups around it while they pass the picture below them through.
    for level in (0..chain.len() - 1).rev() {
        let (parents, gi) = chain[level];
        let Some(g) = parents.get(gi) else { break };
        if !passes_through(g, has_clipped(parents, gi), doc.mode) {
            break;
        }
        if let Some(bg) = board_background(g) {
            out.insert(0, bg);
        }
        let mut under: Vec<Layer> = parents[..gi].to_vec();
        under.append(&mut out);
        // An artboard draws over what is under it only inside the board, which is where the
        // Adjustment Layer renders anyway (hr_canvas::layer_rect).
        out = under;
    }
    out
}
