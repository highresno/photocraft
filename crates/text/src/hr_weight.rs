//! fork(guides-fields-text): Weight for every font (UPSTREAM.md › Text Weight and Stroke). A font
//! without a Weight axis gets its glyph outlines thinned or thickened from its own weight to the
//! one Magnus set (`CharStyle::thickness`), with these rules:
//!
//! - every edge moves by the same amount, but never past the middle of a stem (thinner) or of a
//!   counter or gap (thicker), so hairlines and the eye of an "e" survive ([`Outline::weigh`]);
//! - the baseline and the capital height stay where they were;
//! - letters move apart (or closer) by what they grew, so the gaps between them stay ([`advance`]).

use photocraft_doc::text::CharStyle;

use crate::embolden::{Outline, shifts};

/// How far each edge moves per weight unit, in ems: a stem gets twice this heavier. From Regular
/// (stems near 0.09 em) it reaches a usual Black (0.19 em) at 900 and a Thin (0.03 em) at 100.
const EM_PER_UNIT: f32 = 0.0001;
/// The most a point moves, as a share of the stem, counter or gap in front of it. Two facing edges
/// both move, so under a half always leaves something between them.
const ROOM: f64 = 0.4;
/// A usual capital height in ems: what keeps its height when the outline grows.
const CAP_HEIGHT: f64 = 0.7;
/// Outlines with more points than this (no real glyph) skip the search for facing edges, which
/// takes the square of the count.
const MAX_FACING_POINTS: usize = 2000;

/// How far each edge of a glyph drawn at `size_px` moves outward (negative: inward), in pixels.
pub(crate) fn radius(st: &CharStyle, size_px: f32) -> f32 {
    let r = st.weight_delta() * EM_PER_UNIT * size_px;
    if r.is_finite() { r } else { 0.0 }
}

/// What each letter's advance grows by (negative: shrinks), in pixels.
pub(crate) fn advance(st: &CharStyle, size_px: f32) -> f32 {
    2.0 * radius(st, size_px)
}

impl Outline {
    /// Moves every edge outward by `r` (negative: inward) and sets the glyph in the middle of its
    /// new advance when `sideways` (see the module docs). `size` is the em in the outline's units.
    pub(crate) fn weigh(&mut self, r: f64, size: f64, sideways: bool) {
        let area = self.signed_area();
        if !(r.is_finite() && r != 0.0 && size.is_finite() && size > 0.0 && area.is_finite() && area != 0.0) {
            return;
        }
        // Thinning the ink is thickening the white around it: the same moves, the other way.
        let sign = area.signum() * r.signum();
        let mut moves: Vec<Vec<(f64, f64)>> = self.contours.iter().map(|c| shifts(&c.pts, r.abs(), sign)).collect();
        let edges: Vec<[(f64, f64); 2]> =
            self.contours.iter().flat_map(|c| c.pts.iter().zip(c.pts.iter().cycle().skip(1)).map(|(a, b)| [*a, *b])).collect();
        if edges.len() <= MAX_FACING_POINTS {
            for (c, moves) in self.contours.iter().zip(&mut moves) {
                for (p, m) in c.pts.iter().zip(moves) {
                    let len = m.0.hypot(m.1);
                    let room = facing(*p, *m, &edges) * ROOM;
                    if len > room {
                        *m = (m.0 * room / len, m.1 * room / len);
                    }
                }
            }
        }
        // The outline grew by `r` below the baseline and above the capitals: squeeze it back.
        let cap = CAP_HEIGHT * size;
        let squeeze = cap / (cap + 2.0 * r).max(cap * 0.5);
        let dx = if sideways { r } else { 0.0 };
        for (c, moves) in self.contours.iter_mut().zip(moves) {
            for (p, m) in c.pts.iter_mut().zip(moves) {
                *p = (p.0 + m.0 + dx, (p.1 + m.1 + r) * squeeze);
            }
        }
    }
}

/// The distance from `p`, going the way of `dir`, to the nearest edge it does not touch itself;
/// infinite when nothing is in front of it.
fn facing(p: (f64, f64), dir: (f64, f64), edges: &[[(f64, f64); 2]]) -> f64 {
    let len = dir.0.hypot(dir.1);
    if !(len > 0.0 && len.is_finite()) {
        return f64::INFINITY;
    }
    let u = (dir.0 / len, dir.1 / len);
    let mut best = f64::INFINITY;
    for [a, b] in edges {
        if *a == p || *b == p {
            continue;
        }
        let (e, w) = ((b.0 - a.0, b.1 - a.1), (a.0 - p.0, a.1 - p.1));
        let den = u.0 * e.1 - u.1 * e.0;
        if den == 0.0 {
            continue;
        }
        let t = (w.0 * e.1 - w.1 * e.0) / den;
        let s = (w.0 * u.1 - w.1 * u.0) / den;
        if t > 1e-6 && t < best && (0.0..=1.0).contains(&s) {
            best = t;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrifa::outline::OutlinePen;

    /// A ring: a `size` square with a hole `stem` in from its edges, standing on the baseline.
    fn ring(size: f32, stem: f32) -> Outline {
        let mut o = Outline::default();
        let mut square = |a: f32, b: f32, ccw: bool| {
            o.move_to(a, a);
            let (p, q) = if ccw { ((b, a), (a, b)) } else { ((a, b), (b, a)) };
            o.line_to(p.0, p.1);
            o.line_to(b, b);
            o.line_to(q.0, q.1);
            o.line_to(a, a);
            o.close();
        };
        square(0.0, size, true);
        square(stem, size - stem, false);
        o
    }

    fn xs(o: &Outline, contour: usize) -> (f64, f64) {
        o.contours[contour].pts.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)))
    }

    #[test]
    fn heavier_and_lighter_change_the_stems_both_ways_and_keep_the_height() {
        let stem = |r: f64| {
            let mut o = ring(70.0, 20.0);
            o.weigh(r, 100.0, false);
            let top = o.contours[0].pts.iter().map(|p| p.1).fold(f64::MIN, f64::max);
            assert!((top - 70.0).abs() < 1e-6, "the capital height stays: {top}");
            xs(&o, 1).0 - xs(&o, 0).0
        };
        assert!(stem(-3.0) < stem(0.0) && stem(0.0) < stem(3.0));
    }

    #[test]
    fn hairlines_and_small_counters_survive_any_weight() {
        for (stem, r) in [(1.0, -8.0), (34.0, 8.0)] {
            let mut o = ring(70.0, stem);
            o.weigh(r, 100.0, true);
            let (outer, hole) = (xs(&o, 0), xs(&o, 1));
            assert!(outer.0 < hole.0 && hole.0 < hole.1 && hole.1 < outer.1, "stem {stem}, r {r}: {outer:?} {hole:?}");
        }
    }

    #[test]
    fn a_letter_stays_in_the_middle_of_its_new_advance() {
        let mut o = ring(70.0, 20.0);
        o.weigh(3.0, 100.0, true);
        let (lo, hi) = xs(&o, 0);
        // It grew by 6 and so did its advance: the same room on both sides as before.
        assert!(lo.abs() < 1e-6 && (hi - 76.0).abs() < 1e-6, "{lo}..{hi}");
    }

    #[test]
    fn hostile_radii_change_nothing() {
        for (r, size) in [(f64::NAN, 100.0), (f64::INFINITY, 100.0), (0.0, 100.0), (3.0, 0.0), (3.0, f64::NAN)] {
            let mut o = ring(70.0, 20.0);
            o.weigh(r, size, true);
            assert_eq!(o, ring(70.0, 20.0));
        }
    }
}
