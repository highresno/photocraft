//! fork(guides-fields-text): the Stroke of text (UPSTREAM.md › Text Weight and Stroke): an outline
//! round each letter with the width and colour of its characters (`CharStyle::stroke_width_pt`,
//! `stroke_color`) and the position and corners of the layer (`photocraft_doc::text::TextStroke`).
//!
//! An outside stroke is painted before every letter, so it never covers a neighbour; a centred or
//! inside one after them. The stroke follows the outline as drawn: weighted, warped, along a path.

use photocraft_doc::{LineJoin, StrokeAlign};

use super::*;

/// How far a mitered corner may reach, as a multiple of the stroke width; a sharper one is cut.
pub const MITER_LIMIT: f64 = 6.0;
/// How far a round corner may stray from its circle, in output pixels.
const ROUND_TOLERANCE: f64 = 0.05;

/// The glyphs and decorations stroked alike.
struct StrokePass {
    color: Color,
    /// In text-space pixels.
    width: f32,
    /// Whether the fill hides what is behind it. If not, an outside stroke is cut out under it.
    opaque: bool,
    pass: Pass,
}

/// The layout's strokes, in the order of the text.
fn passes(layout: &TextLayout, warp: Option<&Warp>) -> Vec<StrokePass> {
    let mut out: Vec<StrokePass> = Vec::new();
    // Each style's pass: found once per style, not per glyph.
    let of_style: Vec<Option<usize>> = layout
        .styles
        .iter()
        .map(|st| {
            let width = st.stroke_width_pt * layout.px_per_pt;
            let (color, opaque) = (st.stroke_color, st.color.alpha >= 1.0);
            if !(width > 0.0 && width.is_finite() && color.alpha > 0.0) {
                return None;
            }
            Some(out.iter().position(|p| p.color == color && p.width == width && p.opaque == opaque).unwrap_or_else(|| {
                out.push(StrokePass { color, width, opaque, pass: Pass::default() });
                out.len() - 1
            }))
        })
        .collect();
    if out.is_empty() {
        return out;
    }
    let slot = |style: u32| of_style.get(style as usize).copied().flatten();
    for (i, g) in layout.glyphs.iter().enumerate() {
        if let Some(p) = slot(g.style).and_then(|k| out.get_mut(k))
            && glyph_is_placed(layout, g, warp)
        {
            p.pass.glyphs.push(i);
        }
    }
    for (i, d) in layout.decorations.iter().enumerate() {
        if let Some(p) = slot(d.style).and_then(|k| out.get_mut(k)) {
            p.pass.decorations.push(i);
        }
    }
    out
}

/// Whether any text has a visible stroke.
pub fn has_stroke(layout: &TextLayout) -> bool {
    layout.styles.iter().any(|st| st.stroke_width_pt > 0.0 && st.stroke_color.alpha > 0.0)
}

/// How far the stroke reaches from the outline, in text-space pixels.
fn reach(align: StrokeAlign, width: f32) -> f64 {
    let w = f64::from(width);
    if align == StrokeAlign::Center { w / 2.0 } else { w }
}

/// Draws the stroke's shape for `p` through `transform` (text space → sink space).
fn draw_stroke(layout: &TextLayout, transform: &Xform, sink: &mut impl LineSink, p: &StrokePass, warp: Option<&Warp>) {
    // The outline is flattened at output size, but offset in text space, so a stretched layer
    // stretches its stroke like its letters.
    let scale = transform.max_scale();
    if !(scale.is_finite() && scale > 1e-9) {
        return;
    }
    let mut s = Stroker {
        inner: sink,
        post: transform.mul(&Xform([1.0 / scale, 0.0, 0.0, 1.0 / scale, 0.0, 0.0])),
        half: reach(layout.stroke.align, p.width) * scale,
        join: layout.stroke.join,
        pts: Vec::new(),
    };
    draw(layout, &Xform([scale, 0.0, 0.0, scale, 0.0, 0.0]), &mut s, Some(&p.pass), warp);
    s.flush();
}

/// Adds the strokes' extent (sink space) to `b`.
pub(super) fn bounds(layout: &TextLayout, transform: &Xform, warp: Option<&Warp>, b: &mut Bounds) {
    if layout.stroke.align == StrokeAlign::Inside {
        return;
    }
    for p in passes(layout, warp) {
        draw_stroke(layout, transform, b, &p, warp);
    }
}

/// Where the strokes are painted: the accumulator of one render and its budgets.
pub(super) struct Target<'a> {
    pub acc: &'a mut [f32],
    pub size: (usize, usize),
    pub format: PixelFormat,
    pub antialias: AntiAlias,
    pub dirty_rows: &'a mut [bool],
    pub pass_pixels: &'a mut u64,
}

/// Paints the strokes that go behind the letters (`behind`) or over them. `None` when a buffer
/// could not be reserved or the pixel budget ran out.
pub(super) fn paint(layout: &TextLayout, xf: &Xform, warp: Option<&Warp>, behind: bool, t: &mut Target<'_>) -> Option<()> {
    if (layout.stroke.align == StrokeAlign::Outside) != behind || !has_stroke(layout) {
        return Some(());
    }
    let (w, h) = t.size;
    let stride = t.format.mode.color_channels() + 1;
    for p in passes(layout, warp) {
        let mut b = Bounds::default();
        draw_stroke(layout, xf, &mut b, &p, warp);
        let sub = b.rect.map(rect_from_bounds).unwrap_or(Rect::EMPTY).intersect(&Rect::new(0, 0, w as i32, h as i32));
        if sub.is_empty() {
            continue;
        }
        let (sw, sh) = (sub.width() as usize, sub.height() as usize);
        *t.pass_pixels = t.pass_pixels.checked_add((sw as u64).checked_mul(sh as u64)?).filter(|&n| n <= MAX_PASS_PIXELS)?;
        let xf = Xform([1.0, 0.0, 0.0, 1.0, -f64::from(sub.x0), -f64::from(sub.y0)]).mul(xf);
        let mut cov = Coverage::try_new(sw, sh)?;
        draw_stroke(layout, &xf, &mut cov, &p, warp);
        let mut cov = cov.finish()?;
        // An inside stroke is the half within the letters; an outside one round see-through
        // letters is the half outside them.
        let inside = layout.stroke.align == StrokeAlign::Inside;
        if inside || (behind && !p.opaque) {
            let mut fill = Coverage::try_new(sw, sh)?;
            draw(layout, &xf, &mut fill, Some(&p.pass), warp);
            for (c, f) in cov.iter_mut().zip(fill.finish()?) {
                *c *= if inside { f } else { 1.0 - f };
            }
        }
        for (y, row) in cov.chunks(sw).enumerate() {
            if row.iter().any(|&c| c != 0.0)
                && let Some(dirty) = t.dirty_rows.get_mut(sub.y0 as usize + y)
            {
                *dirty = true;
            }
        }
        composite(t.acc, w, sub, &cov, stride, &color_in(&t.format, &p.color), p.color.alpha.clamp(0.0, 1.0), t.antialias);
    }
    Some(())
}

/// Turns the closed contours drawn into it into the band `half` wide on both sides of them.
///
/// The band is laid down as one box per line and one wedge per corner, all wound the same way, so
/// where they overlap (a tight curve, a wide stroke) the winding only grows and no hole opens, as
/// it would between two offset curves that cross.
struct Stroker<'a, S: LineSink> {
    inner: &'a mut S,
    post: Xform,
    half: f64,
    join: LineJoin,
    pts: Vec<(f64, f64)>,
}

impl<S: LineSink> LineSink for Stroker<'_, S> {
    fn line(&mut self, p0: (f64, f64), p1: (f64, f64)) {
        let finite = |p: (f64, f64)| p.0.is_finite() && p.1.is_finite();
        if !(finite(p0) && finite(p1)) {
            return;
        }
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
        if !self.pts.last().is_some_and(|&l| near(l, p0)) {
            self.flush();
            self.pts.push(p0);
        }
        if !near(p0, p1) {
            self.pts.push(p1);
        }
    }
}

impl<S: LineSink> Stroker<'_, S> {
    fn polygon(&mut self, pts: &[(f64, f64)]) {
        for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            self.inner.line(self.post.apply(a.0, a.1), self.post.apply(b.0, b.1));
        }
    }

    /// Strokes the contour collected so far.
    fn flush(&mut self) {
        let pts = std::mem::take(&mut self.pts);
        // Each line of the closed contour with its normal, `half` long, to the left of travel.
        let lines: Vec<_> = pts
            .iter()
            .zip(pts.iter().cycle().skip(1))
            .filter_map(|(&a, &b)| {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = dx.hypot(dy);
                (len > 1e-6 && len.is_finite()).then(|| (a, b, (-dy / len * self.half, dx / len * self.half)))
            })
            .collect();
        for (&(a, b, n), &(_, _, m)) in lines.iter().zip(lines.iter().cycle().skip(1)) {
            self.polygon(&[(a.0 + n.0, a.1 + n.1), (a.0 - n.0, a.1 - n.1), (b.0 - n.0, b.1 - n.1), (b.0 + n.0, b.1 + n.1)]);
            self.corner(b, n, m);
        }
    }

    /// The wedge on the outside of the turn at `p`, from normal `n` to normal `m`.
    fn corner(&mut self, p: (f64, f64), n: (f64, f64), m: (f64, f64)) {
        let (cross, dot) = (n.0 * m.1 - n.1 * m.0, n.0 * m.0 + n.1 * m.1);
        let turn = cross.atan2(dot);
        if turn == 0.0 || !turn.is_finite() {
            return;
        }
        // Turning left opens the wedge on the right side, and the other way round. Both go round
        // `p` the way the boxes are wound.
        let (from, to) = if turn > 0.0 { ((-n.0, -n.1), (-m.0, -m.1)) } else { (m, n) };
        let at = |v: (f64, f64)| (p.0 + v.0, p.1 + v.1);
        let mut wedge = vec![p, at(from)];
        let angle = turn.abs();
        match self.join {
            LineJoin::Bevel => {}
            LineJoin::Miter => {
                let c = (angle / 2.0).cos();
                if c * MITER_LIMIT >= 1.0 {
                    let k = 1.0 / (2.0 * c * c);
                    wedge.push(at(((from.0 + to.0) * k, (from.1 + to.1) * k)));
                }
            }
            LineJoin::Round => {
                let step = 2.0 * (1.0 - ROUND_TOLERANCE / self.half.max(ROUND_TOLERANCE)).acos();
                let steps = (angle / step.max(0.02)).ceil().clamp(1.0, 256.0) as usize;
                for i in 1..steps {
                    let (sin, cos) = (angle * i as f64 / steps as f64).sin_cos();
                    wedge.push(at((from.0 * cos - from.1 * sin, from.0 * sin + from.1 * cos)));
                }
            }
        }
        wedge.push(at(to));
        self.polygon(&wedge);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The band round `pts`, rasterised on a 40 × 40 canvas.
    fn band(pts: &[(f64, f64)], half: f64, join: LineJoin) -> Vec<f32> {
        let mut c = Coverage::try_new(40, 40).unwrap();
        let mut s = Stroker { inner: &mut c, post: Xform::IDENTITY, half, join, pts: Vec::new() };
        for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            s.line(*a, *b);
        }
        s.flush();
        c.finish().unwrap()
    }

    fn at(v: &[f32], x: usize, y: usize) -> f32 {
        v[y * 40 + x]
    }

    const SQUARE: [(f64, f64); 4] = [(12.0, 12.0), (28.0, 12.0), (28.0, 28.0), (12.0, 28.0)];

    #[test]
    fn the_band_lies_on_both_sides_and_leaves_the_middle_in_either_winding() {
        let mut back = SQUARE;
        back.reverse();
        for pts in [SQUARE, back] {
            let v = band(&pts, 4.0, LineJoin::Miter);
            assert_eq!((at(&v, 20, 9), at(&v, 20, 14), at(&v, 20, 20), at(&v, 20, 6)), (1.0, 1.0, 0.0, 0.0));
        }
    }

    #[test]
    fn corners_differ_miter_round_bevel() {
        let ink = |j| band(&SQUARE, 6.0, j).iter().sum::<f32>();
        let (m, r, b) = (ink(LineJoin::Miter), ink(LineJoin::Round), ink(LineJoin::Bevel));
        assert!(m > r && r > b, "miter {m} round {r} bevel {b}");
        // A miter reaches the corner of the grown square; a bevel cuts it off.
        assert_eq!(at(&band(&SQUARE, 6.0, LineJoin::Miter), 6, 6), 1.0);
        assert_eq!(at(&band(&SQUARE, 6.0, LineJoin::Bevel), 6, 6), 0.0);
    }

    #[test]
    fn a_stroke_wider_than_a_dot_leaves_no_hole_in_it() {
        let dot: Vec<(f64, f64)> = (0..64).map(|i| f64::from(i) * std::f64::consts::TAU / 64.0).map(|a| (20.0 + 3.0 * a.cos(), 20.0 + 3.0 * a.sin())).collect();
        for join in [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel] {
            let v = band(&dot, 10.0, join);
            for (x, y) in [(20, 20), (24, 20), (20, 15), (26, 26)] {
                assert!(at(&v, x, y) > 0.99, "{join:?} at {x},{y}: {}", at(&v, x, y));
            }
        }
    }
}
