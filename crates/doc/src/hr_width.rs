//! fork(vector-tools): variable stroke width (UPSTREAM.md › Width tool).
//!
//! A [`WidthProfile`] says how wide a stroke is along one subpath: width points at a fraction `t`
//! of the subpath's length, each with a factor for the left and the right side (1 = the stroke's
//! own weight, so Weight scales the whole stroke). Between the points the width follows a monotone
//! curve: it never overshoots a point. Two points at the same `t` make a step.
//! Left is the side `(dy, -dx)` of the path's direction.

use serde::{Deserialize, Serialize};

/// Points one profile may have.
pub const MAX_WIDTH_POINTS: usize = 512;
/// The largest factor of a side.
pub const MAX_WIDTH_FACTOR: f64 = 10_000.0;
/// Points closer than this are at the same place (a step).
const SAME: f64 = 1e-7;

fn is_false(b: &bool) -> bool {
    !*b
}

/// One width point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidthPoint {
    /// Fraction `0..=1` of the subpath's length.
    pub t: f64,
    /// Factors of half the stroke's weight.
    pub left: f64,
    pub right: f64,
    /// A helper that keeps the far side of a closed shape at its width; not shown as a point.
    #[serde(skip_serializing_if = "is_false")]
    pub auto: bool,
}

impl WidthPoint {
    pub fn new(t: f64, left: f64, right: f64) -> Self {
        WidthPoint { t, left, right, auto: false }
    }
    fn even(&self) -> bool {
        (self.left - 1.0).abs() < 1e-6 && (self.right - 1.0).abs() < 1e-6
    }
}

/// The width along one subpath; no points = the plain weight everywhere.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidthProfile {
    pub points: Vec<WidthPoint>,
}

/// The built-in profiles: id, name.
pub const PRESETS: [(&str, &str); 7] = [
    ("uniform", "Uniform"),
    ("lens", "Lens"),
    ("taperStart", "Taper Start"),
    ("taperEnd", "Taper End"),
    ("pinch", "Pinch"),
    ("teardrop", "Teardrop"),
    ("wave", "Wave"),
];

impl WidthProfile {
    pub fn new(points: Vec<WidthPoint>) -> Self {
        let mut p = WidthProfile { points };
        p.sort();
        p
    }

    /// A built-in profile by id (`None` = no such profile).
    pub fn preset(id: &str) -> Option<Self> {
        let list: &[(f64, f64)] = match id {
            "uniform" => &[],
            "lens" => &[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)],
            "taperStart" => &[(0.0, 0.0), (1.0, 1.0)],
            "taperEnd" => &[(0.0, 1.0), (1.0, 0.0)],
            "pinch" => &[(0.0, 1.0), (0.5, 0.25), (1.0, 1.0)],
            "teardrop" => &[(0.0, 0.0), (0.2, 1.0), (1.0, 0.0)],
            "wave" => &[(0.0, 0.3), (0.25, 1.0), (0.5, 0.3), (0.75, 1.0), (1.0, 0.3)],
            _ => return None,
        };
        Some(Self::new(list.iter().map(|&(t, w)| WidthPoint::new(t, w, w)).collect()))
    }

    /// Put the points in order along the path (points at one place keep their order).
    pub fn sort(&mut self) {
        self.points.sort_by(|a, b| a.t.total_cmp(&b.t));
    }

    /// The plain weight everywhere.
    pub fn is_uniform(&self) -> bool {
        self.points.iter().all(WidthPoint::even)
    }

    /// The largest factor of either side (1 without points).
    pub fn widest(&self) -> f64 {
        self.points.iter().flat_map(|p| [p.left, p.right]).reduce(f64::max).unwrap_or(1.0)
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.points.len() > MAX_WIDTH_POINTS {
            return Err("a stroke can have at most 512 width points");
        }
        for p in &self.points {
            if !(0.0..=1.0).contains(&p.t) {
                return Err("a width point's place must be between 0 and 1");
            }
            if !(0.0..=MAX_WIDTH_FACTOR).contains(&p.left) || !(0.0..=MAX_WIDTH_FACTOR).contains(&p.right) {
                return Err("a width point's width must be between 0 and 10000 times the weight");
            }
        }
        Ok(())
    }

    /// The profile on a closed subpath without a seam: equal points at both ends become one.
    pub fn closed(mut self) -> Self {
        if self.points.len() > 2
            && let (Some(a), Some(b)) = (self.points.first().copied(), self.points.last().copied())
            && a.t < SAME
            && b.t > 1.0 - SAME
            && (a.left - b.left).abs() < 1e-6
            && (a.right - b.right).abs() < 1e-6
        {
            self.points.pop();
        }
        self
    }

    /// The curve through the points, ready to be evaluated.
    pub fn curve(&self, closed: bool) -> WidthCurve {
        let mut pts: Vec<WidthPoint> = if closed { self.clone().closed().points } else { self.points.clone() };
        pts.sort_by(|a, b| a.t.total_cmp(&b.t));
        if closed && !pts.is_empty() {
            // The width runs on round the shape: the points repeat on both sides.
            let round = |d: f64| pts.iter().map(move |p| WidthPoint { t: p.t + d, ..*p }).collect::<Vec<_>>();
            let mut all = round(-1.0);
            all.extend(pts.iter().copied());
            all.extend(round(1.0));
            pts = all;
        }
        let left = tangents(&pts, |p| p.left);
        let right = tangents(&pts, |p| p.right);
        WidthCurve { pts, left, right }
    }
}

/// Incoming and outgoing slope at every point (monotone cubic, Fritsch–Carlson).
fn tangents(pts: &[WidthPoint], y: impl Fn(&WidthPoint) -> f64) -> Vec<(f64, f64)> {
    let secant = |i: usize| -> Option<(f64, f64)> {
        let (a, b) = (pts.get(i)?, pts.get(i + 1)?);
        let h = b.t - a.t;
        (h > SAME).then(|| (h, (y(b) - y(a)) / h))
    };
    (0..pts.len())
        .map(|i| match (i.checked_sub(1).and_then(secant), secant(i)) {
            (Some((h0, d0)), Some((h1, d1))) => {
                let m = if d0 * d1 <= 0.0 { 0.0 } else { 3.0 * (h0 + h1) / ((2.0 * h1 + h0) / d0 + (h1 + 2.0 * h0) / d1) };
                (m, m)
            }
            (Some((_, d)), None) | (None, Some((_, d))) => (d, d),
            (None, None) => (0.0, 0.0),
        })
        .collect()
}

/// A [`WidthProfile`] ready to be evaluated.
#[derive(Clone, Debug, Default)]
pub struct WidthCurve {
    pts: Vec<WidthPoint>,
    left: Vec<(f64, f64)>,
    right: Vec<(f64, f64)>,
}

impl WidthCurve {
    /// The factors `(left, right)` just before and just after `t` (they differ at a step).
    pub fn around(&self, t: f64) -> ((f64, f64), (f64, f64)) {
        let (Some(first), Some(last)) = (self.pts.first(), self.pts.last()) else { return ((1.0, 1.0), (1.0, 1.0)) };
        // The first point at `t` or later, and the first one past it.
        let lo = self.pts.partition_point(|p| p.t < t - SAME);
        let hi = self.pts.partition_point(|p| p.t <= t + SAME);
        if lo < hi {
            let (a, b) = (self.pts.get(lo).unwrap_or(first), self.pts.get(hi - 1).unwrap_or(last));
            return ((a.left, a.right), (b.left, b.right));
        }
        let v = match (lo.checked_sub(1).and_then(|i| self.pts.get(i).map(|p| (i, p))), self.pts.get(lo)) {
            (Some((i, a)), Some(b)) => {
                let h = b.t - a.t;
                let u = (t - a.t) / h;
                let side = |y0: f64, y1: f64, m: &[(f64, f64)]| {
                    let m0 = m.get(i).map_or(0.0, |s| s.1) * h;
                    let m1 = m.get(i + 1).map_or(0.0, |s| s.0) * h;
                    let (u2, u3) = (u * u, u * u * u);
                    ((2.0 * u3 - 3.0 * u2 + 1.0) * y0 + (u3 - 2.0 * u2 + u) * m0 + (3.0 * u2 - 2.0 * u3) * y1 + (u3 - u2) * m1).max(0.0)
                };
                (side(a.left, b.left, &self.left), side(a.right, b.right, &self.right))
            }
            (Some((_, a)), None) => (a.left, a.right),
            (None, Some(b)) => (b.left, b.right),
            (None, None) => (1.0, 1.0),
        };
        (v, v)
    }

    /// The factors `(left, right)` at `t`.
    pub fn at(&self, t: f64) -> (f64, f64) {
        self.around(t).1
    }

    /// Where the points are, within `0..=1`.
    pub fn places(&self) -> impl Iterator<Item = f64> + '_ {
        self.pts.iter().map(|p| p.t).filter(|t| (0.0..=1.0).contains(t))
    }
}

impl crate::ShapeStroke {
    /// The width profile of subpath `i` (`None` = the plain weight).
    pub fn width_profile(&self, i: usize) -> Option<&WidthProfile> {
        self.widths.get(i).or(self.widths.first().filter(|_| self.widths.len() == 1)).filter(|p| !p.is_uniform())
    }

    /// Whether any part has another width than the weight.
    pub fn has_widths(&self) -> bool {
        self.widths.iter().any(|p| !p.is_uniform())
    }

    /// The weight, or the widest place's when that is wider: how far the stroke can reach.
    pub fn reach_width(&self) -> f32 {
        let widest = self.widths.iter().map(WidthProfile::widest).fold(1.0, f64::max);
        if widest.is_finite() { (f64::from(self.width) * widest) as f32 } else { self.width }
    }

    /// Set the profiles in their shortest form: none when all are plain, one when all are alike.
    pub fn set_widths(&mut self, mut widths: Vec<WidthProfile>) {
        if widths.iter().all(WidthProfile::is_uniform) {
            widths.clear();
        } else if widths.len() > 1 && widths.windows(2).all(|w| w.first() == w.last()) {
            widths.truncate(1);
        }
        self.widths = widths;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn width_goes_through_its_points_and_never_past_them() {
        let p = WidthProfile::new(vec![WidthPoint::new(0.0, 1.0, 1.0), WidthPoint::new(0.3, 4.0, 1.0), WidthPoint::new(1.0, 0.0, 1.0)]);
        let c = p.curve(false);
        assert!(near(c.at(0.3), (4.0, 1.0)) && near(c.at(1.0), (0.0, 1.0)));
        for i in 0..=100 {
            let (l, r) = c.at(f64::from(i) / 100.0);
            assert!((0.0..=4.0 + 1e-9).contains(&l) && (r - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn closed_shapes_have_no_seam() {
        let p = WidthProfile::new(vec![WidthPoint::new(0.1, 3.0, 3.0), WidthPoint::new(0.6, 1.0, 1.0)]);
        let c = p.curve(true);
        assert!(near(c.at(0.0), c.at(1.0)) && c.at(0.0).0 > 1.0);
        let slope = |t: f64| (c.at(t + 1e-4).0 - c.at(t).0) / 1e-4;
        assert!((slope(0.0) - slope(1.0 - 1e-4)).abs() < 0.05);
        // A taper cannot meet itself: it steps at the seam.
        let t = WidthProfile::preset("taperEnd").unwrap().closed().curve(true);
        assert!(near(t.around(0.0).0, (0.0, 0.0)) && near(t.around(0.0).1, (1.0, 1.0)));
        assert_eq!(WidthProfile::preset("lens").unwrap().closed().points.len(), 2);
    }

    #[test]
    fn old_files_load_and_plain_strokes_store_nothing() {
        let s: crate::ShapeStroke = serde_json::from_str(r#"{"width": 4.0}"#).unwrap();
        assert!(s.widths.is_empty() && !serde_json::to_string(&s).unwrap().contains("widths"));
        let mut v = s;
        v.set_widths(vec![WidthProfile::preset("lens").unwrap(); 3]);
        assert_eq!(v.widths.len(), 1);
        assert_eq!(serde_json::from_str::<crate::ShapeStroke>(&serde_json::to_string(&v).unwrap()).unwrap(), v);
    }

    #[test]
    fn bad_widths_are_refused() {
        for p in [WidthPoint::new(f64::NAN, 1.0, 1.0), WidthPoint::new(2.0, 1.0, 1.0), WidthPoint::new(0.5, -1.0, 1.0), WidthPoint::new(0.5, 1.0, f64::INFINITY)] {
            assert!(WidthProfile { points: vec![p] }.validate().is_err());
        }
    }
}
