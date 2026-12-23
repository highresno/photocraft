//! fork(vector-tools): what the Width tool's drags do to width points (UPSTREAM.md › Width tool), without
//! the UI: the shape as the tool sees it, its points and handles, and the profiles a drag gives.

use photocraft_doc::hr_width::{WidthPoint, WidthProfile};
use photocraft_doc::{LayerId, Path, ShapeStroke, StrokeAlign};

use super::{Place, Track};

/// A new point this close (fraction of the length) to a hidden helper point replaces it.
const NEAR_AUTO: f64 = 0.12;

/// A width point: layer, subpath, place along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub layer: LayerId,
    pub sub: usize,
    pub t: f64,
}

impl Pick {
    pub fn is(&self, o: &Pick) -> bool {
        self.layer == o.layer && self.sub == o.sub && (self.t - o.t).abs() < 1e-6
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    /// The point itself.
    Point,
    /// A handle, on the path's left or right side.
    Side(bool),
    /// A place on the stroke without a point.
    New,
}

/// What a drag holds: the pressed point and grip, every point that changes with it, and whether
/// the points are copied.
pub struct Hold<'a> {
    pub at: Pick,
    pub grip: Grip,
    pub picks: &'a [Pick],
    pub copy: bool,
}

/// A stroked shape as the tool sees it.
#[derive(Clone)]
pub struct Shape {
    pub id: LayerId,
    pub path: Path,
    pub stroke: ShapeStroke,
    /// A Line tool line, to be turned into a stroke.
    pub line: bool,
}

impl Shape {
    pub fn half(&self) -> f64 {
        f64::from(self.stroke.width) / 2.0
    }

    /// Inside or Outside: drawn on one side only.
    pub fn one_sided(&self) -> bool {
        self.stroke.align != StrokeAlign::Center && self.path.subpaths.iter().all(|s| s.closed)
    }

    /// One profile per subpath, ready to edit.
    pub fn profiles(&self) -> Vec<WidthProfile> {
        self.path
            .subpaths
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let p = self.stroke.width_profile(i).cloned().unwrap_or_default();
                if s.closed { p.closed() } else { p }
            })
            .collect()
    }

    /// The points shown: not the helpers of a closed shape.
    pub fn points(&self) -> Vec<(Pick, WidthPoint)> {
        let mut out = Vec::new();
        for (sub, (s, p)) in self.path.subpaths.iter().zip(self.profiles()).enumerate() {
            out.extend(p.points.iter().filter(|q| !(q.auto && s.closed)).map(|q| (Pick { layer: self.id, sub, t: q.t }, *q)));
        }
        out
    }

    /// On which side of the path (left?) an Inside or Outside stroke is drawn at `at`.
    fn drawn_left(&self, at: &Place) -> bool {
        let n = at.left();
        let (x, y) = (at.point.0 + n.0 * 1.5, at.point.1 + n.1 * 1.5);
        let (px, py) = (x.floor() as i32, y.floor() as i32);
        let fill = crate::path_coverage(&self.path, photocraft_doc::Rect::new(px, py, px + 1, py + 1));
        let filled = fill.first().is_some_and(|c| *c > 0.5);
        filled == (self.stroke.align == StrokeAlign::Inside)
    }

    /// The handles of a point: side (left?) and place.
    pub fn handles(&self, at: &Place, (l, r): (f64, f64)) -> Vec<(bool, [f64; 2])> {
        let n = at.left();
        let end = |left: bool, d: f64| {
            let k = if left { d } else { -d };
            (left, [at.point.0 + n.0 * k, at.point.1 + n.1 * k])
        };
        if self.one_sided() { vec![end(self.drawn_left(at), (l + r) * self.half())] } else { vec![end(true, l * self.half()), end(false, r * self.half())] }
    }
}

/// Put a point at `t` with the width the stroke has there; a plain stroke gets points that keep
/// the rest as it is.
pub fn insert(p: &mut WidthProfile, t: f64, closed: bool) {
    let (l, r) = p.curve(closed).at(t);
    if p.points.is_empty() {
        if closed {
            p.points.push(WidthPoint { t: (t + 0.5).fract(), left: 1.0, right: 1.0, auto: true });
        } else {
            p.points = vec![WidthPoint::new(0.0, 1.0, 1.0), WidthPoint::new(1.0, 1.0, 1.0)];
        }
    }
    let gap = |a: f64, b: f64| {
        let d = (a - b).abs();
        if closed { d.min(1.0 - d) } else { d }
    };
    p.points.retain(|q| !(gap(q.t, t) < 1e-6 || (q.auto && gap(q.t, t) < NEAR_AUTO)));
    p.points.push(WidthPoint::new(t, l, r));
    p.sort();
}

/// The profiles of the drag's shapes with the pointer at `to`, and where its points are now.
pub fn moved(base: &[Shape], d: &Hold<'_>, to: [f64; 2], alt: bool) -> Option<(Vec<Vec<WidthProfile>>, Vec<Pick>)> {
    let main = base.iter().find(|s| s.id == d.at.layer)?;
    let track = Track::new(main.path.subpaths.get(d.at.sub)?);
    let mut picks = d.picks.to_vec();
    let mut out: Vec<Vec<WidthProfile>> = base.iter().map(Shape::profiles).collect();
    let closed = |pick: &Pick| base.iter().find(|s| s.id == pick.layer).and_then(|s| s.path.subpaths.get(pick.sub)).is_some_and(|s| s.closed);
    let index = |pick: &Pick| base.iter().position(|s| s.id == pick.layer);
    if d.grip == Grip::Point {
        // Along the stroke: every picked point moves as far (in fractions of its own path).
        let now = track.nearest((to[0], to[1]))?.t;
        let step = now - d.at.t;
        let mut taken: Vec<(usize, usize, WidthPoint)> = Vec::new();
        for pick in d.picks {
            let i = index(pick)?;
            let p = out.get_mut(i)?.get_mut(pick.sub)?;
            let k = p.points.iter().position(|q| (q.t - pick.t).abs() < 1e-6)?;
            let q = if d.copy { *p.points.get(k)? } else { p.points.remove(k) };
            taken.push((i, pick.sub, q));
        }
        for ((i, sub, q), pick) in taken.into_iter().zip(&mut picks) {
            let t = q.t + step;
            let t = if closed(pick) { t.rem_euclid(1.0) } else { t.clamp(0.0, 1.0) };
            let p = out.get_mut(i)?.get_mut(sub)?;
            // Never on top of another point: that would be a step.
            let mut free = t;
            while p.points.iter().any(|o| (o.t - free).abs() < 1e-5) {
                free = if free < 0.5 { free + 2e-5 } else { free - 2e-5 };
            }
            pick.t = free;
            p.points.push(WidthPoint { t: free, ..q });
            p.sort();
        }
        return Some((out, picks));
    }
    // The width: the edge of the stroke goes to the pointer.
    let at = track.place(d.at.t)?;
    let n = at.left();
    let off = (to[0] - at.point.0) * n.0 + (to[1] - at.point.1) * n.1;
    let left = match d.grip {
        Grip::Side(left) => left,
        _ => off >= 0.0,
    };
    let reach = if matches!(d.grip, Grip::Side(_)) { if left { off } else { -off } } else { off.abs() }.max(0.0);
    let (l0, r0) = main.profiles().get(d.at.sub)?.curve(closed(&d.at)).at(d.at.t);
    let half = main.half().max(1e-6);
    let one_sided = main.one_sided();
    let step = if one_sided { reach / (2.0 * half) - (l0 + r0) / 2.0 } else { reach / half - if left { l0 } else { r0 } };
    // The same px on every picked point, whatever its stroke's weight.
    for pick in d.picks {
        let i = index(pick)?;
        let is_closed = closed(pick);
        let k = half / base.get(i)?.half().max(1e-6);
        let p = out.get_mut(i)?.get_mut(pick.sub)?;
        if !p.points.iter().any(|q| !q.auto && (q.t - pick.t).abs() < 1e-6) {
            insert(p, pick.t, is_closed);
        }
        let q = p.points.iter_mut().find(|q| (q.t - pick.t).abs() < 1e-6)?;
        let both = !alt || one_sided;
        if left || both {
            q.left = (q.left + step * k).max(0.0);
        }
        if !left || both {
            q.right = (q.right + step * k).max(0.0);
        }
    }
    Some((out, picks))
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;
