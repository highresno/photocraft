//! fork: the Vector Brush (UPSTREAM.md › Vector Brush tool). A freehand stroke, its width from the
//! pen's pressure, becomes one filled vector shape: crisp at any zoom, exported as a vector, and
//! still a brush stroke afterwards.
//!
//! The shape's path (`ShapeLayer::path`, what PSD, SVG and every other reader see) is the stroke's
//! outline. The layer's own XMP packet (`hrphoto:vectorBrush`) keeps what drew it: the raw trace
//! with its pressure, and the brush settings. `vector.brushEdit` changes the settings of strokes
//! already drawn (size, pressure, smoothness, taper) and draws their outline again. A stroke that
//! was moved, scaled or turned as a whole keeps this (the trace follows, the size scales); one
//! reshaped by hand (anchors moved, Smooth, Knife) is a plain shape from then on.
//!
//! - `vector.brush`: a new stroke, into the active Vector layer (or a new one), or into the group
//!   `into` names (Animation Mode's frame drawings).
//! - `vector.brushEdit`: new settings for the selected strokes.
//!
//! The outline: the trace is resampled, smoothed and thinned, each sample gets a radius from its
//! pressure and the tapers, every two neighbouring samples become the hull of their two circles,
//! and the union of the hulls is fitted with smooth curves. A union of hulls, unlike offsetting
//! the two sides, stays filled where the stroke crosses or folds over itself.

use std::sync::Arc;

use kurbo::{BezPath, Shape as _};
use photocraft_color::Color;
use photocraft_doc::{Fill, Layer, LayerContent, LayerId, Path, ShapeLayer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use vectorcraft_geom::{FillRule as VFillRule, PathData};
use vectorcraft_pathops as po;

use super::hr_vector_tools_cmds::to_photo_like;
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, refresh_shape};
use crate::{EngineError, Result, Session};

const BRUSH: &str = "vector.brush";
const EDIT: &str = "vector.brushEdit";
const ATTR: &str = "hrphoto:vectorBrush=\"";

/// More trace points than any drag gives; a longer list is refused.
const MAX_POINTS: usize = 20_000;
/// Samples the outline is built from, at most (a very long stroke is sampled more sparsely).
const MAX_SAMPLES: usize = 6_000;
/// The widest stroke.
pub const MAX_SIZE: f64 = 2_000.0;

/// A Vector Brush's settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// The widest the stroke gets, at full pressure (px).
    pub size: f64,
    /// How much a light touch thins the stroke: 0 = always `size`, 100 = down to nothing.
    pub pressure: f64,
    /// How much of the hand's wobble is smoothed away (0..100).
    pub smooth: f64,
    /// The stroke narrows to a point over this length at its start (px; 0 = none).
    #[serde(rename = "taperStart")]
    pub taper_start: f64,
    /// … and at its end.
    #[serde(rename = "taperEnd")]
    pub taper_end: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { size: 10.0, pressure: 80.0, smooth: 50.0, taper_start: 0.0, taper_end: 0.0 }
    }
}

impl Settings {
    /// The stroke's half width at pressure `p` (0..1), before tapering. Shared with the canvas's
    /// live preview so what is drawn while dragging matches what is made.
    pub fn radius(&self, p: f64) -> f64 {
        let k = (self.pressure / 100.0).clamp(0.0, 1.0);
        let p = if p.is_finite() { p.clamp(0.0, 1.0) } else { 1.0 };
        (0.5 * self.size * (1.0 - k + k * p)).max(0.05)
    }

    fn scaled(self, f: f64) -> Settings {
        Settings { size: (self.size * f).clamp(0.1, MAX_SIZE), taper_start: self.taper_start * f, taper_end: self.taper_end * f, ..self }
    }
}

/// What a stroke layer keeps (its XMP packet).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Live {
    #[serde(flatten)]
    settings: Settings,
    /// The raw trace: x, y, pressure, x, y, pressure, …
    pts: Vec<f32>,
    /// Anchor counts of the outline it drew, per subpath, and a few of its anchors: a change made
    /// elsewhere is matched against these.
    counts: Vec<usize>,
    marks: Vec<[f64; 2]>,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn read(xmp: &str) -> Option<Live> {
    let start = xmp.find(ATTR)? + ATTR.len();
    let rest = xmp.get(start..)?;
    let end = rest.find('"')?;
    serde_json::from_str(&unescape(rest.get(..end)?)).ok()
}

fn packet(live: &Live) -> Option<Arc<str>> {
    let json = serde_json::to_string(live).ok()?;
    Some(Arc::from(format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" {ATTR}{}\"/></rdf:RDF></x:xmpmeta>",
        escape(&json)
    )))
}

/// Whether `layer` is a Vector Brush stroke, and its settings.
pub fn settings_of(layer: &Layer) -> Option<Settings> {
    if !matches!(layer.content, LayerContent::Shape(_)) {
        return None;
    }
    layer.xmp.as_deref().and_then(read).map(|l| l.settings)
}

// ---------------------------------------------------------------------------------------------
// Geometry

#[derive(Clone, Copy)]
struct Sample {
    x: f64,
    y: f64,
    p: f64,
}

/// The trace resampled evenly along its length (pressure interpolated).
fn resample(raw: &[Sample]) -> Vec<Sample> {
    let length: f64 = raw.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum();
    let Some(first) = raw.first().copied() else { return Vec::new() };
    if length < 1e-6 {
        return vec![first];
    }
    let step = (length / MAX_SAMPLES as f64).max(0.75);
    let mut out = vec![first];
    let mut carry = 0.0;
    for w in raw.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = (b.x - a.x).hypot(b.y - a.y);
        if d < 1e-9 {
            continue;
        }
        let mut t = step - carry;
        while t <= d {
            let f = t / d;
            out.push(Sample { x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f, p: a.p + (b.p - a.p) * f });
            t += step;
        }
        carry = d - (t - step);
    }
    if let Some(last) = raw.last().copied()
        && out.last().is_some_and(|q| (q.x - last.x).hypot(q.y - last.y) > step * 0.25)
    {
        out.push(last);
    }
    out
}

/// A Gaussian blur of the samples' positions (`sigma` in samples) and a light one of the pressure.
/// The ends stay where they are: the window narrows towards them.
fn smooth(s: &[Sample], sigma: f64) -> Vec<Sample> {
    let n = s.len();
    if n < 3 {
        return s.to_vec();
    }
    let blur = |i: usize, sigma: f64, get: &dyn Fn(&Sample) -> f64| -> f64 {
        let reach = ((sigma * 2.5).ceil() as usize).min(i).min(n - 1 - i);
        if reach == 0 || sigma < 0.05 {
            return s.get(i).map_or(0.0, get);
        }
        let (mut sum, mut wsum) = (0.0, 0.0);
        for j in (i - reach)..=(i + reach) {
            let d = j as f64 - i as f64;
            let w = (-(d * d) / (2.0 * sigma * sigma)).exp();
            if let Some(q) = s.get(j) {
                sum += w * get(q);
                wsum += w;
            }
        }
        if wsum > 0.0 { sum / wsum } else { s.get(i).map_or(0.0, get) }
    };
    (0..n)
        .map(|i| Sample { x: blur(i, sigma, &|q| q.x), y: blur(i, sigma, &|q| q.y), p: blur(i, 2.0, &|q| q.p) })
        .collect()
}

/// A point of the stroke's spine with its radius.
#[derive(Clone, Copy, Debug)]
struct Disc {
    x: f64,
    y: f64,
    r: f64,
}

/// Fewer discs where nothing changes: Douglas–Peucker over position and radius together.
fn thin(d: &[Disc], tol: f64) -> Vec<Disc> {
    if d.len() < 3 {
        return d.to_vec();
    }
    let mut keep = vec![false; d.len()];
    if let Some(k) = keep.first_mut() {
        *k = true;
    }
    if let Some(k) = keep.last_mut() {
        *k = true;
    }
    let mut stack = vec![(0usize, d.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        if b <= a + 1 {
            continue;
        }
        let (Some(pa), Some(pb)) = (d.get(a), d.get(b)) else { continue };
        let (dx, dy) = (pb.x - pa.x, pb.y - pa.y);
        let len2 = dx * dx + dy * dy;
        let mut worst = (0.0, a);
        for i in (a + 1)..b {
            let Some(q) = d.get(i) else { continue };
            let t = if len2 > 0.0 { (((q.x - pa.x) * dx + (q.y - pa.y) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let off = (pa.x + t * dx - q.x).hypot(pa.y + t * dy - q.y);
            let dr = (pa.r + t * (pb.r - pa.r) - q.r).abs();
            let e = off.max(dr);
            if e > worst.0 {
                worst = (e, i);
            }
        }
        if worst.0 > tol {
            if let Some(k) = keep.get_mut(worst.1) {
                *k = true;
            }
            stack.push((a, worst.1));
            stack.push((worst.1, b));
        }
    }
    d.iter().zip(keep).filter_map(|(q, k)| k.then_some(*q)).collect()
}

/// The spine of a stroke: smoothed, with radii, thinned.
fn spine(raw: &[Sample], st: &Settings) -> Vec<Disc> {
    let even = resample(raw);
    let step = {
        let length: f64 = even.windows(2).map(|w| (w[1].x - w[0].x).hypot(w[1].y - w[0].y)).sum();
        if even.len() > 1 { length / (even.len() - 1) as f64 } else { 1.0 }
    };
    // Up to 14 px of wobble smoothed away at 100.
    let sigma = (st.smooth / 100.0).clamp(0.0, 1.0).powf(1.3) * 14.0 / step.max(0.1);
    let s = smooth(&even, sigma);
    let mut along = Vec::with_capacity(s.len());
    let mut acc = 0.0;
    for (i, q) in s.iter().enumerate() {
        if i > 0
            && let Some(prev) = s.get(i - 1)
        {
            acc += (q.x - prev.x).hypot(q.y - prev.y);
        }
        along.push(acc);
    }
    let total = acc;
    let ease = |t: f64| {
        let t = t.clamp(0.0, 1.0);
        t * (2.0 - t)
    };
    let discs: Vec<Disc> = s
        .iter()
        .zip(&along)
        .map(|(q, &at)| {
            let mut f = 1.0;
            if st.taper_start > 0.0 {
                f *= ease(at / st.taper_start);
            }
            if st.taper_end > 0.0 {
                f *= ease((total - at) / st.taper_end);
            }
            Disc { x: q.x, y: q.y, r: (st.radius(q.p) * f).max(0.05) }
        })
        .collect();
    let tol = (st.size * 0.01).clamp(0.05, 0.3);
    thin(&discs, tol)
}

fn circle(bp: &mut BezPath, c: kurbo::Point, r: f64) {
    let arc = kurbo::Arc::new(c, (r, r), 0.0, -std::f64::consts::TAU, 0.0);
    bp.move_to(kurbo::Point::new(c.x + r, c.y));
    bp.extend(arc.append_iter(0.01));
    bp.close_path();
}

/// The hull of two discs, as a closed path wound the same way as [`circle`].
fn hull(bp: &mut BezPath, a: Disc, b: Disc) {
    let (ca, cb) = (kurbo::Point::new(a.x, a.y), kurbo::Point::new(b.x, b.y));
    let d = ca.distance(cb);
    if d + a.r.min(b.r) <= a.r.max(b.r) + 1e-9 {
        let big = if a.r >= b.r { a } else { b };
        return circle(bp, kurbo::Point::new(big.x, big.y), big.r);
    }
    let phi = (cb.y - ca.y).atan2(cb.x - ca.x);
    let theta = ((a.r - b.r) / d).clamp(-1.0, 1.0).acos();
    let at = |c: kurbo::Point, r: f64, ang: f64| kurbo::Point::new(c.x + r * ang.cos(), c.y + r * ang.sin());
    bp.move_to(at(ca, a.r, phi + theta));
    bp.line_to(at(cb, b.r, phi + theta));
    bp.extend(kurbo::Arc::new(cb, (b.r, b.r), phi + theta, -2.0 * theta, 0.0).append_iter(0.01));
    bp.line_to(at(ca, a.r, phi - theta));
    bp.extend(kurbo::Arc::new(ca, (a.r, a.r), phi - theta, -(std::f64::consts::TAU - 2.0 * theta), 0.0).append_iter(0.01));
    bp.close_path();
}

/// The filled outline of the stroke `raw` drawn with `st`.
fn outline(raw: &[Sample], st: &Settings) -> std::result::Result<Path, String> {
    let discs = spine(raw, st);
    let mut bp = BezPath::new();
    match discs.as_slice() {
        [] => return Err("the stroke is empty".into()),
        [one] => circle(&mut bp, kurbo::Point::new(one.x, one.y), one.r),
        _ => {
            for w in discs.windows(2) {
                if let [a, b] = w {
                    hull(&mut bp, *a, *b);
                }
            }
        }
    }
    let united = po::try_normalize(&PathData::from_bezpath(&bp), VFillRule::NonZero).map_err(|e| e.to_string())?;
    // Fewer, smooth anchors: refit each contour within a fraction of a pixel.
    let fit = photocraft_hr_fit::Fit { tolerance: (st.size * 0.02).clamp(0.08, 0.35), corner_angle_deg: 50.0, snap_lines: true, snap_arcs: true, refit: true };
    let mut contours: Vec<vectorcraft_geom::SubPath> = united
        .subpaths
        .iter()
        .filter(|sp| sp.closed && sp.anchors.len() >= 2)
        .map(|sp| photocraft_hr_fit::fit_subpath(sp, &fit))
        .collect();
    // Specks smaller than a hundredth of a pixel squared are sweep noise.
    contours.retain(|sp| {
        let mut b = BezPath::new();
        sp.to_bezpath_into(&mut b);
        b.area().abs() > 0.01
    });
    if contours.is_empty() {
        return Err("the stroke has no area".into());
    }
    Ok(to_photo_like(&PathData::new(contours), &Path::default()))
}

fn fingerprint(path: &Path) -> (Vec<usize>, Vec<[f64; 2]>) {
    let counts = path.subpaths.iter().map(|s| s.knots.len()).collect();
    let all: Vec<[f64; 2]> = path.subpaths.iter().flat_map(|s| s.knots.iter()).map(|k| [k.anchor.x, k.anchor.y]).collect();
    let n = all.len();
    let picks = 12.min(n);
    let marks = (0..picks).filter_map(|i| all.get(i * n / picks.max(1)).copied()).collect();
    (counts, marks)
}

fn live_for(raw: &[Sample], settings: Settings, path: &Path) -> Live {
    let (counts, marks) = fingerprint(path);
    let pts = raw.iter().flat_map(|q| [q.x as f32, q.y as f32, q.p as f32]).collect();
    Live { settings, pts, counts, marks }
}

fn samples_of(live: &Live) -> Vec<Sample> {
    live.pts.chunks_exact(3).filter_map(|c| match c {
        [x, y, p] => Some(Sample { x: f64::from(*x), y: f64::from(*y), p: f64::from(*p) }),
        _ => None,
    }).collect()
}

/// The affine map `[a, b, c, d, e, f]` taking `from` onto `to`, if one does to within `tol`.
fn affine(from: &[[f64; 2]], to: &[[f64; 2]], tol: f64) -> Option<[f64; 6]> {
    if from.len() != to.len() || from.len() < 3 {
        return None;
    }
    let mut m = [[0.0f64; 3]; 3];
    let (mut bx, mut by) = ([0.0f64; 3], [0.0f64; 3]);
    for (p, q) in from.iter().zip(to) {
        let r = [p[0], p[1], 1.0];
        for (i, ri) in r.iter().enumerate() {
            for (j, rj) in r.iter().enumerate() {
                m[i][j] += ri * rj;
            }
            bx[i] += ri * q[0];
            by[i] += ri * q[1];
        }
    }
    let det3 = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det3(&m);
    if !d.is_finite() || d.abs() < 1e-12 {
        return None;
    }
    let solve = |b: [f64; 3]| {
        let mut out = [0.0; 3];
        for (c, o) in out.iter_mut().enumerate() {
            let mut mc = m;
            for (row, bv) in mc.iter_mut().zip(b) {
                row[c] = bv;
            }
            *o = det3(&mc) / d;
        }
        out
    };
    let [a, c, e] = solve(bx);
    let [b, dd, f] = solve(by);
    let fits = from.iter().zip(to).all(|(p, q)| (a * p[0] + c * p[1] + e - q[0]).hypot(b * p[0] + dd * p[1] + f - q[1]) <= tol);
    let t = [a, b, c, dd, e, f];
    (fits && t.iter().all(|v| v.is_finite())).then_some(t)
}

/// `live` matched to the layer's `current` path: unchanged, or moved, scaled or turned as a whole
/// (the trace follows). `None` when it was reshaped some other way.
fn reconcile(live: &Live, current: &Path) -> Option<Live> {
    let (counts, marks) = fingerprint(current);
    if counts != live.counts {
        return None;
    }
    if marks == live.marks {
        return Some(live.clone());
    }
    let size = marks.iter().fold(1.0f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let t = affine(&live.marks, &marks, 0.05 + size * 1e-6)?;
    let mut out = live.clone();
    for c in out.pts.chunks_exact_mut(3) {
        if let [x, y, _] = c {
            let (px, py) = (f64::from(*x), f64::from(*y));
            *x = (t[0] * px + t[2] * py + t[4]) as f32;
            *y = (t[1] * px + t[3] * py + t[5]) as f32;
        }
    }
    let scale = (t[0] * t[3] - t[1] * t[2]).abs().sqrt();
    if scale.is_finite() && scale > 1e-6 {
        out.settings = out.settings.scaled(scale);
    }
    out.marks = marks;
    Some(out)
}

// ---------------------------------------------------------------------------------------------
// Commands

fn number(cmd: &str, p: &Value, key: &str, range: std::ops::RangeInclusive<f64>) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|v| v.is_finite() && range.contains(v))
            .map(Some)
            .ok_or_else(|| bad(cmd, format!("`{key}` must be a number from {} to {}", range.start(), range.end()))),
    }
}

/// `base` with what `p` gives.
fn settings_from(cmd: &str, p: &Value, base: Settings) -> Result<Settings> {
    Ok(Settings {
        size: number(cmd, p, "size", 0.1..=MAX_SIZE)?.unwrap_or(base.size),
        pressure: number(cmd, p, "pressure", 0.0..=100.0)?.unwrap_or(base.pressure),
        smooth: number(cmd, p, "smoothness", 0.0..=100.0)?.unwrap_or(base.smooth),
        taper_start: number(cmd, p, "taperStart", 0.0..=10_000.0)?.unwrap_or(base.taper_start),
        taper_end: number(cmd, p, "taperEnd", 0.0..=10_000.0)?.unwrap_or(base.taper_end),
    })
}

fn trace(p: &Value) -> Result<Vec<Sample>> {
    let list = p.get("points").and_then(Value::as_array).ok_or_else(|| bad(BRUSH, "missing `points` ([[x, y, pressure?], …])"))?;
    if list.len() > MAX_POINTS {
        return Err(bad(BRUSH, format!("at most {MAX_POINTS} points")));
    }
    let mut out: Vec<Sample> = Vec::with_capacity(list.len());
    for v in list {
        let a = v.as_array().ok_or_else(|| bad(BRUSH, "each point is [x, y] or [x, y, pressure]"))?;
        let (Some(x), Some(y)) = (a.first().and_then(Value::as_f64), a.get(1).and_then(Value::as_f64)) else {
            return Err(bad(BRUSH, "each point is [x, y] or [x, y, pressure]"));
        };
        let pr = a.get(2).and_then(Value::as_f64).unwrap_or(1.0);
        if !x.is_finite() || !y.is_finite() || !pr.is_finite() || x.abs() > 1e7 || y.abs() > 1e7 {
            return Err(bad(BRUSH, "points must be finite numbers"));
        }
        let q = Sample { x, y, p: pr.clamp(0.0, 1.0) };
        match out.last_mut() {
            Some(last) if (last.x - x).hypot(last.y - y) <= 1e-3 => last.p = last.p.max(q.p),
            _ => out.push(q),
        }
    }
    if out.is_empty() {
        return Err(bad(BRUSH, "drag to paint"));
    }
    Ok(out)
}

fn brush(s: &mut Session, p: &Value) -> Result<Value> {
    let raw = trace(p)?;
    let settings = settings_from(BRUSH, p, Settings::default())?;
    let fg = s.tools.foreground;
    let color = super::params::color_param(BRUSH, p, "color", fg)?;
    let path = outline(&raw, &settings).map_err(|e| bad(BRUSH, e))?;
    let live = live_for(&raw, settings, &path);
    let into = match p.get("into") {
        None | Some(Value::Null) => None,
        Some(v) => Some(LayerId(v.as_u64().ok_or_else(|| bad(BRUSH, "`into` must be a group layer's id"))?)),
    };
    let layer_name = match p.get("layerName") {
        None | Some(Value::Null) => None,
        Some(Value::String(n)) if !n.trim().is_empty() => Some(n.clone()),
        Some(_) => return Err(bad(BRUSH, "`layerName` must be a name that isn't empty")),
    };
    if let Some(g) = into {
        let d = s.active().ok_or(EngineError::NoDocument)?;
        let l = d.doc.layer(g).ok_or(EngineError::NoLayer(g))?;
        if !l.is_group() {
            return Err(bad(BRUSH, "`into` must be a group layer"));
        }
        let locks = d.doc.effective_locks(g);
        if locks.all || locks.pixels {
            return Err(bad(BRUSH, "that layer is locked"));
        }
    }
    let mut sh = ShapeLayer { path, fill: Some(Fill::Solid(Color::rgba(color[0], color[1], color[2], color[3]))), stroke: None, ..Default::default() };
    photocraft_vector::flatten::validate_shape(&sh.path, None).map_err(|e| bad(BRUSH, e))?;
    let id = s.edit("Vector Brush", |doc, active| {
        refresh_shape(doc, &mut sh);
        let name = layer_name.unwrap_or_else(|| doc.next_layer_name("Brush Stroke"));
        let mut layer = Layer::new(name, LayerContent::Shape(sh));
        layer.xmp = packet(&live);
        let id = layer.id;
        match into {
            Some(g) => {
                let children = doc.path_of(g).and_then(|path| doc.layer_at_mut(&path)).and_then(Layer::children_mut).ok_or(EngineError::NoLayer(g))?;
                children.push(layer);
            }
            None => {
                crate::hr_vector_layer::insert_shape(doc, *active, layer);
            }
        }
        *active = Some(id);
        Ok(id)
    })?;
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let knots: usize = d.doc.layer(id).and_then(|l| match &l.content {
        LayerContent::Shape(sh) => Some(sh.path.subpaths.iter().map(|sp| sp.knots.len()).sum()),
        _ => None,
    }).unwrap_or(0);
    Ok(json!({"layer": id.0, "anchors": knots}))
}

/// The selected Vector Brush strokes (a selected Vector layer stands for those in it).
pub fn selected_strokes(s: &Session) -> Vec<LayerId> {
    let Some(d) = s.active() else { return Vec::new() };
    let sel = d.selected_layers();
    d.doc
        .walk()
        .into_iter()
        .filter(|(_, _, l)| sel.contains(&l.id) || crate::hr_vector_layer::owner(&d.doc, l.id).is_some_and(|v| v != l.id && sel.contains(&v)))
        .filter(|(_, _, l)| settings_of(l).is_some())
        .map(|(_, _, l)| l.id)
        .collect()
}

fn brush_edit(s: &mut Session, p: &Value) -> Result<Value> {
    let ids: Vec<LayerId> = match p.get("layers") {
        None | Some(Value::Null) => selected_strokes(s),
        Some(Value::Array(a)) => a.iter().map(|v| v.as_u64().map(LayerId).ok_or_else(|| bad(EDIT, "`layers` holds layer ids"))).collect::<Result<_>>()?,
        Some(_) => return Err(bad(EDIT, "`layers` holds layer ids")),
    };
    if ids.is_empty() {
        return Err(bad(EDIT, "select the brush strokes to change"));
    }
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let mut plans: Vec<(LayerId, Path, Live)> = Vec::new();
    let mut reshaped = 0usize;
    for id in &ids {
        let l = d.doc.layer(*id).ok_or(EngineError::NoLayer(*id))?;
        let (LayerContent::Shape(sh), Some(live)) = (&l.content, l.xmp.as_deref().and_then(read)) else { continue };
        let locks = d.doc.effective_locks(*id);
        if locks.all || locks.pixels {
            return Err(bad(EDIT, "a selected stroke is locked"));
        }
        let Some(live) = reconcile(&live, &sh.path) else {
            reshaped += 1;
            continue;
        };
        let settings = settings_from(EDIT, p, live.settings)?;
        let raw = samples_of(&live);
        let path = outline(&raw, &settings).map_err(|e| bad(EDIT, e))?;
        let next = live_for(&raw, settings, &path);
        plans.push((*id, path, next));
    }
    if plans.is_empty() {
        return Err(bad(EDIT, if reshaped > 0 { "these strokes were reshaped by hand and are plain shapes now" } else { "select the brush strokes to change" }));
    }
    let changed: Vec<u64> = plans.iter().map(|(id, _, _)| id.0).collect();
    s.edit("Edit Brush Stroke", |doc, _| {
        let snapshot = doc.clone();
        for (id, path, live) in plans {
            let l = doc.layer_mut(id).ok_or(EngineError::NoLayer(id))?;
            let LayerContent::Shape(sh) = &mut l.content else { continue };
            sh.path = path;
            sh.live = None;
            sh.psd_raw = None;
            sh.cache = None;
            refresh_shape(&snapshot, sh);
            l.xmp = packet(&live);
        }
        Ok(())
    })?;
    Ok(json!({"layers": changed, "reshaped": reshaped}))
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: BRUSH,
            label: "Vector Brush",
            menu: &[],
            shortcut: None,
            params: r##"{"points":[[x,y,pressure 0..1=1],…],"size":px=10 (width at full pressure),"pressure":0..100=80 (how much a light touch thins the stroke),"smoothness":0..100=50,"taperStart":px=0,"taperEnd":px=0,"color":"#rrggbb"=foreground,"into":group id? (else the active Vector layer or a new one),"layerName":str?} (a freehand brush stroke as a filled vector shape that stays editable with vector.brushEdit) → {layer,anchors}"##,
            enabled: has_doc,
            run: brush,
            journal: true,
        },
        CommandSpec {
            id: EDIT,
            label: "Edit Brush Stroke",
            menu: &[],
            shortcut: None,
            params: r#"{"size":px?,"pressure":0..100?,"smoothness":0..100?,"taperStart":px?,"taperEnd":px?,"layers":[id]? (default the selected strokes)} (new settings for Vector Brush strokes; their outline is drawn again; strokes reshaped by hand are left as they are) → {layers,reshaped}"#,
            enabled: has_doc,
            run: brush_edit,
            journal: true,
        },
    ]
}

#[cfg(test)]
#[path = "hr_vector_brush_tests.rs"]
mod tests;
