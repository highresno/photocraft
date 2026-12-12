//! fork(animation): Mask per Frame (UPSTREAM.md › Animation mode). Any layer with a layer mask can draw its
//! mask frame by frame, whatever its kind (pixel, vector, type, smart object, adjustment, group).
//! The layer keeps a list of mask cells, each a mask shown from its first frame for its length;
//! the layer's own `mask` always holds the mask of the cell at the playhead (that is what draws and
//! what painting changes), and [`store`] writes a painted mask back into that cell.
//!
//! A layer drawn per frame (`hr_anim::is_frames`) needs none of this: each drawing keeps its own
//! mask already.

use crate::{Layer, LayerId, LayerMask};

/// One mask of a layer's Mask per Frame, shown on frames `start .. start + len`.
#[derive(Clone, Debug, PartialEq)]
pub struct HrMaskCell {
    /// Session-only identity (fresh on load and on Duplicate Layer), from the layer id counter so
    /// it never equals a layer id.
    pub id: u64,
    pub start: u32,
    pub len: u32,
    /// The mask on these frames (`None`: no mask there). Stored switched on; whether it applies is
    /// the layer's switch.
    pub mask: Option<LayerMask>,
}

impl HrMaskCell {
    pub fn new(start: u32, len: u32, mask: Option<LayerMask>) -> Self {
        HrMaskCell { id: LayerId::fresh().0, start, len: len.max(1), mask: mask.map(on) }
    }
    pub fn covers(&self, f: u32) -> bool {
        f >= self.start && f - self.start < self.len
    }
    pub fn end(&self) -> u32 {
        self.start.saturating_add(self.len)
    }
}

fn on(mut m: LayerMask) -> LayerMask {
    m.enabled = true;
    m
}

/// Whether the layer draws its mask per frame.
pub fn is_on(layer: &Layer) -> bool {
    !layer.hr_mask_frames.is_empty()
}

/// The cell shown at frame `f`: the one covering it, else the last one before it (held), else
/// the first.
pub fn shown(cells: &[HrMaskCell], f: u32) -> Option<usize> {
    if let Some(i) = cells.iter().position(|c| c.covers(f)) {
        return Some(i);
    }
    let before = cells.iter().enumerate().filter(|(_, c)| c.start <= f).max_by_key(|(_, c)| c.start).map(|(i, _)| i);
    before.or_else(|| cells.iter().enumerate().min_by_key(|(_, c)| c.start).map(|(i, _)| i))
}

/// The layer holding mask cell `id`.
pub fn owner_of(doc: &crate::Document, id: u64) -> Option<LayerId> {
    fn rec(layers: &[Layer], id: u64, depth: usize) -> Option<LayerId> {
        for l in layers {
            if l.hr_mask_frames.iter().any(|c| c.id == id) {
                return Some(l.id);
            }
            if depth < 64
                && let Some(ch) = l.children()
                && let Some(found) = rec(ch, id, depth + 1)
            {
                return Some(found);
            }
        }
        None
    }
    rec(&doc.layers, id, 0)
}

/// Make room for the cells in `keep`: other cells they overlap are trimmed, and removed when
/// covered whole (the same rule as drawings).
pub fn resolve(cells: &mut Vec<HrMaskCell>, keep: &[u64]) {
    let kept: Vec<(u32, u32)> = cells.iter().filter(|c| keep.contains(&c.id)).map(|c| (c.start, c.end())).collect();
    for c in cells.iter_mut().filter(|c| !keep.contains(&c.id)) {
        let (mut s, mut e) = (c.start, c.end());
        for &(ks, ke) in &kept {
            if ke <= s || ks >= e {
                continue;
            }
            if ks > s {
                e = ks;
            } else if ke < e {
                s = ke;
            } else {
                e = s;
                break;
            }
        }
        c.start = s;
        c.len = e.saturating_sub(s);
    }
    cells.retain(|c| c.len > 0);
    cells.sort_by_key(|c| c.start);
}

/// Show each layer's mask of frame `frame`, keeping whether the layer's mask is switched on.
pub(crate) fn apply(layers: &mut [Layer], frame: u32, depth: usize) {
    for l in layers {
        if let Some(i) = shown(&l.hr_mask_frames, frame)
            && let Some(c) = l.hr_mask_frames.get(i)
        {
            let enabled = l.mask.as_ref().is_none_or(|m| m.enabled);
            let m = c.mask.clone().map(|mut m| {
                m.enabled = enabled;
                m
            });
            if !crate::hr_anim::same_mask(l.mask.as_ref(), m.as_ref()) {
                l.mask = m;
            }
        }
        if depth < 64
            && let Some(ch) = l.children_mut()
        {
            apply(ch, frame, depth + 1);
        }
    }
}

/// A mask painted, added or deleted on a layer with Mask per Frame belongs to the cell at the
/// playhead.
pub(crate) fn store(layers: &mut [Layer], frame: u32, depth: usize) {
    for l in layers {
        if let Some(i) = shown(&l.hr_mask_frames, frame) {
            let now = l.mask.clone();
            if let Some(c) = l.hr_mask_frames.get_mut(i)
                && !crate::hr_anim::same_mask(now.as_ref(), c.mask.as_ref())
            {
                c.mask = now.map(on);
            }
        }
        if depth < 64
            && let Some(ch) = l.children_mut()
        {
            store(ch, frame, depth + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(start: u32, len: u32) -> HrMaskCell {
        HrMaskCell::new(start, len, None)
    }

    #[test]
    fn a_moved_cell_trims_the_ones_it_lands_on() {
        let mut cells = vec![cell(0, 10), cell(10, 10), cell(20, 10)];
        let moved = cells[2].id;
        cells[2].start = 5;
        resolve(&mut cells, &[moved]);
        let spans: Vec<(u32, u32)> = cells.iter().map(|c| (c.start, c.end())).collect();
        assert_eq!(spans, vec![(0, 5), (5, 15), (15, 20)]);
    }

    #[test]
    fn a_frame_between_cells_holds_the_one_before() {
        let cells = vec![cell(0, 3), cell(10, 3)];
        assert_eq!(shown(&cells, 6), Some(0));
        assert_eq!(shown(&cells, 11), Some(1));
    }
}
