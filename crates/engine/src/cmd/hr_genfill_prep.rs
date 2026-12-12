//! fork(generative-fill): what Generative Fill hands the model (UPSTREAM.md › Generative Fill).
//!
//! Transparent pixels (the new canvas of Generative Expand, or an empty layer) have no colour: as
//! plain RGB they read as black, and the model, which sees the crop as its reference image, keeps
//! that black. So every pixel that is transparent or selected is treated as unknown and pre-filled
//! with a soft continuation of the known colours around it (pull-push: average down a pyramid of
//! the known pixels, then fill each gap from the coarser level). The model then repaints a blurry
//! but plausible start instead of a black frame.

/// Pixels at least this opaque count as known image.
const OPAQUE: f32 = 0.5;

/// What the model gets: the crop's colours with the unknown area pre-filled, the area it may
/// repaint (the selection plus every transparent pixel), and whether this is an expansion (much
/// of the selection was empty canvas).
pub(crate) struct Prepared {
    pub px: Vec<[f32; 3]>,
    pub hole: Vec<bool>,
    pub expand: bool,
}

/// `rgba` is the crop at model size, `hole` the selection at model size.
pub(crate) fn prepare(w: usize, h: usize, rgba: &[[f32; 4]], hole: &[bool]) -> Prepared {
    let n = w.saturating_mul(h);
    let mut px = Vec::with_capacity(n);
    let mut out_hole = Vec::with_capacity(n);
    let (mut selected, mut empty) = (0usize, 0usize);
    for i in 0..n {
        let p = rgba.get(i).copied().unwrap_or([0.0; 4]);
        let sel = hole.get(i).copied().unwrap_or(true);
        let clear = p[3] < OPAQUE;
        if sel {
            selected += 1;
            if clear {
                empty += 1;
            }
        }
        px.push([p[0], p[1], p[2]]);
        out_hole.push(sel || clear);
    }
    fill_unknown(&mut px, &out_hole, w, h);
    // More than a fifth of the selection was empty canvas: the user is expanding the image.
    let expand = selected > 0 && empty * 5 > selected;
    Prepared { px, hole: out_hole, expand }
}

/// The prompt the model gets: for an expansion, an explicit instruction to continue the scene
/// into the soft border (the user's words, like "expand image", say little to the model).
pub(crate) fn model_prompt(user: &str, expand: bool) -> String {
    let user = user.trim();
    if !expand {
        return user.to_string();
    }
    let base = "Extend this photo outward: replace the soft blurred border with a natural, sharp, detailed continuation of the scene, matching its lighting, perspective, colours and grain";
    if user.is_empty() { format!("{base}.") } else { format!("{base}. {user}") }
}

/// Fills every `unknown` pixel from the known ones (pull-push). Leaves `px` as it is when nothing
/// is known.
pub(crate) fn fill_unknown(px: &mut [[f32; 3]], unknown: &[bool], w: usize, h: usize) {
    let n = w.saturating_mul(h);
    if n == 0 || px.len() < n || unknown.len() < n {
        return;
    }
    // Level 0: colour and weight (1 known, 0 unknown).
    let mut levels: Vec<(usize, usize, Vec<[f32; 4]>)> = Vec::new();
    let first: Vec<[f32; 4]> = (0..n)
        .map(|i| {
            let c = px.get(i).copied().unwrap_or([0.0; 3]);
            let k = if unknown.get(i).copied().unwrap_or(true) { 0.0 } else { 1.0 };
            [c[0], c[1], c[2], k]
        })
        .collect();
    if !first.iter().any(|p| p[3] > 0.0) {
        return;
    }
    levels.push((w, h, first));
    // Pull: average the known pixels down to 1×1 (at most ~40 levels for any size).
    while let Some((lw, lh, cur)) = levels.last().filter(|(lw, lh, _)| *lw > 1 || *lh > 1) {
        let (nw, nh) = (lw.div_ceil(2), lh.div_ceil(2));
        let mut next = vec![[0.0f32; 4]; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let mut s = [0.0f32; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (sx, sy) = (2 * x + dx, 2 * y + dy);
                    if sx < *lw
                        && sy < *lh
                        && let Some(p) = cur.get(sy * lw + sx)
                    {
                        for k in 0..3 {
                            s[k] += p[k] * p[3];
                        }
                        s[3] += p[3];
                    }
                }
                if let Some(o) = next.get_mut(y * nw + x) {
                    *o = if s[3] > 0.0 { [s[0] / s[3], s[1] / s[3], s[2] / s[3], s[3].min(1.0)] } else { [0.0; 4] };
                }
            }
        }
        levels.push((nw, nh, next));
        if levels.len() > 64 {
            break;
        }
    }
    // Push: from the coarsest level down, fill what a level lacks from the one above it.
    for l in (0..levels.len().saturating_sub(1)).rev() {
        let (cw, ch, coarse) = match levels.get(l + 1) {
            Some((cw, ch, c)) => (*cw, *ch, c.clone()),
            None => continue,
        };
        let Some((fw, fh, fine)) = levels.get_mut(l) else { continue };
        let at = |x: usize, y: usize| coarse.get(y.min(ch - 1) * cw + x.min(cw - 1)).copied().unwrap_or([0.0; 4]);
        for y in 0..*fh {
            let fy = ((y as f32 + 0.5) / 2.0 - 0.5).max(0.0);
            let (y0, ty) = (fy as usize, fy.fract());
            for x in 0..*fw {
                let Some(p) = fine.get_mut(y * *fw + x) else { continue };
                if p[3] >= 1.0 {
                    continue;
                }
                let fx = ((x as f32 + 0.5) / 2.0 - 0.5).max(0.0);
                let (x0, tx) = (fx as usize, fx.fract());
                let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
                let wt = p[3];
                for k in 0..3 {
                    let up = (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty;
                    p[k] = p[k] * wt + up * (1.0 - wt);
                }
                p[3] = 1.0;
            }
        }
    }
    if let Some((_, _, l0)) = levels.first() {
        for (i, p) in l0.iter().enumerate().take(n) {
            if unknown.get(i).copied().unwrap_or(false)
                && let Some(o) = px.get_mut(i)
            {
                *o = [p[0], p[1], p[2]];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_canvas_is_filled_from_the_photo_not_black() {
        // A 16×16 crop: a warm grey photo in the middle, transparent canvas around it, and the
        // whole border selected (as Generative Expand does).
        let (w, h) = (16, 16);
        let inside = |x: usize, y: usize| (4..12).contains(&x) && (4..12).contains(&y);
        let rgba: Vec<[f32; 4]> = (0..w * h).map(|i| if inside(i % w, i / w) { [0.8, 0.7, 0.6, 1.0] } else { [0.0; 4] }).collect();
        let sel: Vec<bool> = (0..w * h).map(|i| !inside(i % w, i / w)).collect();
        let p = prepare(w, h, &rgba, &sel);
        assert!(p.expand);
        let corner = p.px[0];
        assert!(corner[0] > 0.5 && corner[1] > 0.5, "the border takes the photo's colour, got {corner:?}");
        assert!(model_prompt("expand image", true).contains("expand image"));
    }

    #[test]
    fn transparent_pixels_outside_the_selection_are_repainted_too() {
        let (w, h) = (4, 1);
        let rgba = [[1.0, 1.0, 1.0, 1.0], [0.0; 4], [1.0, 1.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0]];
        let p = prepare(w, h, &rgba, &[false, false, true, false]);
        assert_eq!(p.hole, vec![false, true, true, false]);
        assert!(!p.expand, "half the selection is not empty canvas here");
    }

    #[test]
    fn nothing_known_or_bad_sizes_do_not_crash() {
        let mut px = vec![[0.0; 3]; 4];
        fill_unknown(&mut px, &[true; 4], 2, 2);
        fill_unknown(&mut px, &[true; 1], 2, 2);
        fill_unknown(&mut px, &[], 0, 0);
        let _ = prepare(3, 3, &[], &[]);
    }
}
