//! fork(vector-effects): the pattern fills (Halftone, Line Fill, Scribble) (part of `hr_vector_fx_more`).

use super::{Halftone, LineFill, MAX_POINTS, Ramp, Scribble, Shade, bounds, rand2, rebuilt, smooth_through};
use vectorcraft_geom::kurbo;
use vectorcraft_geom::{Anchor, AnchorKind, FillRule, PathData, Point, SubPath};
use vectorcraft_pathops as po;

// ---- Fills ----

/// The pattern's frame: unit vectors along and across, and the box's extent in them.
pub(super) struct Frame {
    u: kurbo::Vec2,
    v: kurbo::Vec2,
    origin: Point,
    umin: f64,
    umax: f64,
    vmin: f64,
    vmax: f64,
}

pub(super) fn frame(b: [f64; 4], angle: f64) -> Frame {
    let (s, c) = angle.to_radians().sin_cos();
    let (u, v) = (kurbo::Vec2::new(c, s), kurbo::Vec2::new(-s, c));
    let origin = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let (mut umin, mut umax, mut vmin, mut vmax) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for q in [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]] {
        let d = Point::new(q[0], q[1]) - origin;
        let (pu, pv) = (d.dot(u), d.dot(v));
        umin = umin.min(pu);
        umax = umax.max(pu);
        vmin = vmin.min(pv);
        vmax = vmax.max(pv);
    }
    Frame { u, v, origin, umin, umax, vmin, vmax }
}

impl Frame {
    fn at(&self, pu: f64, pv: f64) -> Point {
        self.origin + self.u * pu + self.v * pv
    }
}

/// The size at `q` (fraction of the spacing) under `r` over a box `b`; `shade` feeds the "Fill's
/// Gradient" ramp (without one it is even).
pub(super) fn tone(r: &Ramp, b: [f64; 4], q: Point, shade: Option<Shade>) -> f64 {
    // fork(vector-effects): Even is one size (its one slider sets both ends) (UPSTREAM.md › Vector Effects test notes).
    if r.ramp == "none" {
        return r.max / 100.0;
    }
    let c = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let t = match r.ramp.as_str() {
        "none" => 1.0,
        "gradient" => shade.map_or(1.0, |s| s(q)).clamp(0.0, 1.0),
        "radial" => {
            let half = ((b[2] - b[0]).hypot(b[3] - b[1]) / 2.0).max(1e-6);
            1.0 - ((q - c).hypot() / half).clamp(0.0, 1.0)
        }
        _ => {
            let f = frame(b, r.ramp_angle);
            let span = (f.umax - f.umin).max(1e-6);
            1.0 - (((q - c).dot(f.u) - f.umin) / span).clamp(0.0, 1.0)
        }
    };
    let t = if r.invert { 1.0 - t } else { t };
    (r.min + (r.max - r.min) * t) / 100.0
}

pub(super) fn clipped(pattern: &PathData, area: &PathData) -> PathData {
    if pattern.is_empty() {
        return PathData::default();
    }
    po::try_boolean(pattern, FillRule::NonZero, area, FillRule::NonZero, po::BoolOp::Intersect, po::DEFAULT_PRECISION).unwrap_or_default()
}

pub(super) fn halftone(area: &PathData, h: &Halftone, shade: Option<Shade>) -> PathData {
    let Some(b) = bounds(area) else { return PathData::default() };
    let f = frame(b, h.angle);
    let mut s = h.spacing;
    let cells = ((f.umax - f.umin) / s).ceil() * ((f.vmax - f.vmin) / s).ceil();
    if cells > MAX_POINTS as f64 {
        s *= (cells / MAX_POINTS as f64).sqrt();
    }
    let bez = area.to_bezpath();
    let (mut inner, mut edge) = (Vec::new(), Vec::new());
    let nu = ((f.umax - f.umin) / s).ceil().max(1.0) as usize;
    let nv = ((f.vmax - f.vmin) / s).ceil().max(1.0) as usize;
    for j in 0..nv {
        for i in 0..nu {
            let q = f.at(f.umin + (i as f64 + 0.5) * s, f.vmin + (j as f64 + 0.5) * s);
            let size = tone(&h.ramp, b, q, shade) * s;
            if size < 0.02 * s {
                continue;
            }
            let reach = size * 0.75;
            let inside = vectorcraft_geom::hit::fill_contains(&bez, FillRule::NonZero, q);
            let dist = vectorcraft_geom::hit::distance_to_outline(&bez, q);
            if !inside && dist > reach {
                continue;
            }
            let r = size / 2.0;
            let dot = match h.pattern.as_str() {
                "squares" => SubPath::polyline(&[f.at0(q, -r, -r), f.at0(q, r, -r), f.at0(q, r, r), f.at0(q, -r, r)], true),
                "diamonds" => SubPath::polyline(&[f.at0(q, 0.0, -r), f.at0(q, r, 0.0), f.at0(q, 0.0, r), f.at0(q, -r, 0.0)], true),
                _ => circle(q, r),
            };
            if inside && dist > reach { inner.push(dot) } else { edge.push(dot) }
        }
    }
    let mut out = clipped(&PathData::new(edge), area);
    out.subpaths.extend(inner);
    out
}

impl Frame {
    /// `q` moved `du` along and `dv` across.
    fn at0(&self, q: Point, du: f64, dv: f64) -> Point {
        q + self.u * du + self.v * dv
    }
}

pub(super) fn circle(c: Point, r: f64) -> SubPath {
    let k = vectorcraft_geom::shapes::KAPPA * r;
    let pts = [(r, 0.0, 0.0, k), (0.0, r, -k, 0.0), (-r, 0.0, 0.0, -k), (0.0, -r, k, 0.0)];
    let anchors = pts
        .iter()
        .map(|&(x, y, hx, hy)| {
            let p = Point::new(c.x + x, c.y + y);
            Anchor { p, h_in: Point::new(p.x - hx, p.y - hy), h_out: Point::new(p.x + hx, p.y + hy), kind: AnchorKind::Smooth }
        })
        .collect();
    SubPath::new(anchors, true)
}

pub(super) fn line_fill(area: &PathData, l: &LineFill, shade: Option<Shade>) -> PathData {
    let Some(b) = bounds(area) else { return PathData::default() };
    let f = frame(b, l.angle);
    let mut s = l.spacing;
    let lines = ((f.vmax - f.vmin) / s).ceil();
    if lines > 2000.0 {
        s *= lines / 2000.0;
    }
    let nv = ((f.vmax - f.vmin) / s).ceil().max(1.0) as usize;
    let du = (s.min(l.wavelength / 8.0)).max((f.umax - f.umin) / 400.0).max(0.5);
    let nu = ((f.umax - f.umin + 2.0 * s) / du).ceil().max(1.0) as usize;
    let mut subs = Vec::new();
    for j in 0..nv {
        let pv = f.vmin + (j as f64 + 0.5) * s;
        let (mut top, mut bottom) = (Vec::with_capacity(nu + 1), Vec::with_capacity(nu + 1));
        let mut any = false;
        for i in 0..=nu {
            let pu = f.umin - s + i as f64 * du;
            let off = l.wave * (std::f64::consts::TAU * pu / l.wavelength).sin();
            let w = tone(&l.ramp, b, f.at(pu, pv + off), shade) * s;
            any |= w > 0.01;
            let half = (w / 2.0).max(0.005);
            top.push(f.at(pu, pv + off - half));
            bottom.push(f.at(pu, pv + off + half));
        }
        if !any {
            continue;
        }
        bottom.reverse();
        let mut anchors = smooth_through(&top, false).anchors.into_vec();
        anchors.extend(smooth_through(&bottom, false).anchors.into_vec());
        subs.push(SubPath::new(anchors, true));
    }
    clipped(&PathData::new(subs), area)
}

pub(super) fn scribble(area: &PathData, s: &Scribble) -> PathData {
    let Some(b) = bounds(area) else { return PathData::default() };
    let f = frame(b, s.angle);
    let mut sp = s.spacing;
    let rows = ((f.vmax - f.vmin) / sp).ceil();
    if rows > 2000.0 {
        sp *= rows / 2000.0;
    }
    let n = ((f.vmax - f.vmin) / sp).ceil().max(1.0) as usize + 1;
    let jitter = s.variation / 100.0 * sp;
    let pts: Vec<Point> = (0..n)
        .map(|k| {
            let (ju, jv) = rand2(s.seed, k, 0);
            let pu = if k % 2 == 0 { f.umin - s.overshoot } else { f.umax + s.overshoot } + ju * jitter * 2.0;
            f.at(pu, f.vmin + k as f64 * sp + jv * jitter)
        })
        .collect();
    let line = PathData::new(vec![rebuilt(pts, false, s.smooth)]);
    let stroke = po::outline_stroke(&line, s.width, po::Cap::Round, po::Join::Round, 4.0);
    clipped(&stroke, area)
}
