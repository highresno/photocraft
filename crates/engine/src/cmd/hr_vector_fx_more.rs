//! fork(vector-effects): more live vector effects on Vector layers (UPSTREAM.md › More live vector effects).
//!
//! They are stages of a Vector layer's Effects list like Symmetry and Offset Path
//! (`hr_vector_fx`), and run the same way: each one turns the geometry it gets into new geometry,
//! and the result is drawn as real generated shapes.
//!
//! - Path changes: [`TRIM`] (start, end and offset along the path), [`ROUGHEN`], [`WAVE`] (zig
//!   zag or smooth waves), [`ROUND`] (every corner), [`PUCKER`] (pucker and bloat), [`TWIST`].
//! - Copies: [`REPEAT`] (around a circle, in a grid, or along the top shape of the Vector layer,
//!   which then only guides).
//! - [`BLEND`]: steps that turn each shape of the Vector layer into the next one above it, shape
//!   and colour (run by `hr_vector_fx`, which knows the other shapes).
//! - [`LATTICE`]: a grid of points around the shapes; moving a point bends everything inside,
//!   smoothly or straight between points. Straight sides get extra points, so they bend.
//! - Fills that turn a filled shape into a pattern of real shapes in its fill: [`HALFTONE`]
//!   (dots, squares, diamonds), [`LINES`] (engraving lines, thicker where the ramp is dark) and
//!   [`SCRIBBLE`].

use serde::{Deserialize, Serialize};
use serde_json::Value;
use vectorcraft_geom::kurbo::{self, CubicBez, ParamCurve, ParamCurveArclen, ParamCurveDeriv};
use vectorcraft_geom::{Anchor, AnchorKind, FillRule, PathData, Point, SubPath};
use vectorcraft_pathops as po;

pub const TRIM: &str = "vector.fx.trimPath";
pub const ROUGHEN: &str = "vector.fx.roughen";
pub const WAVE: &str = "vector.fx.zigZag";
pub const ROUND: &str = "vector.fx.roundCorners";
pub const PUCKER: &str = "vector.fx.puckerBloat";
pub const TWIST: &str = "vector.fx.twist";
pub const REPEAT: &str = "vector.fx.repeat";
pub const LATTICE: &str = "vector.fx.latticeWarp";
pub const HALFTONE: &str = "vector.fx.halftone";
pub const LINES: &str = "vector.fx.lineFill";
pub const SCRIBBLE: &str = "vector.fx.scribble";
pub const BLEND: &str = "vector.fx.blend";
/// fork(vector-effects): Copy Shape (UPSTREAM.md › Vector Effects test notes).
pub const COPY: &str = "vector.fx.copyShape";

/// Every command of this module.
pub const COMMANDS: [&str; 13] = [LATTICE, TRIM, ROUGHEN, WAVE, ROUND, PUCKER, TWIST, REPEAT, BLEND, HALFTONE, LINES, SCRIBBLE, COPY];

/// fork(vector-effects): Copy Shape: each shape (or copy) the effect gets is replaced by a live copy of another
/// shape layer, picked by name from any layer, centred on it or left where the picked shape is
/// (UPSTREAM.md › Vector Effects test notes). Run by `hr_vector_fx`, which knows the document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CopyShape {
    /// The shape layer to copy (0 = none picked yet).
    pub source: u64,
    /// What of its look comes along: "fill" | "stroke" | "both".
    pub sample: String,
    /// "effects": as its vector effects leave it; "original": the shape as drawn.
    pub appearance: String,
    /// "center": centred on each shape the effect gets; "source": where the picked shape is.
    pub position: String,
}

impl Default for CopyShape {
    fn default() -> Self {
        CopyShape { source: 0, sample: "both".into(), appearance: "effects".into(), position: "center".into() }
    }
}

/// Most anchors one effect makes of one piece, and most pattern shapes in one fill.
const MAX_POINTS: usize = 20_000;
/// How closely lengths along curves are measured.
const ACC: f64 = 0.05;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Trim {
    /// Where the visible part starts and ends, % of the length.
    pub start: f64,
    pub end: f64,
    /// Moves both along the path, % of the length (wraps round on closed paths).
    pub offset: f64,
    /// Each subpath on its own, instead of all of them as one long path.
    pub individually: bool,
}

impl Default for Trim {
    fn default() -> Self {
        Trim { start: 0.0, end: 100.0, offset: 0.0, individually: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Roughen {
    /// How far points move, px.
    pub size: f64,
    /// Points per 100 px of path.
    pub detail: f64,
    pub smooth: bool,
    pub seed: u32,
}

impl Default for Roughen {
    fn default() -> Self {
        Roughen { size: 8.0, detail: 10.0, smooth: false, seed: 1 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wave {
    /// How far each ridge leaves the path, px.
    pub size: f64,
    /// Ridges per segment.
    pub ridges: u32,
    /// Smooth waves instead of a zig zag.
    pub smooth: bool,
}

impl Default for Wave {
    fn default() -> Self {
        Wave { size: 10.0, ridges: 4, smooth: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Round {
    pub radius: f64,
}

impl Default for Round {
    fn default() -> Self {
        Round { radius: 10.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pucker {
    /// −200 (pucker: points out, sides in) to 200 % (bloat: points in, sides out).
    pub amount: f64,
}

impl Default for Pucker {
    fn default() -> Self {
        Pucker { amount: 50.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Twist {
    /// Turn at the middle, degrees (none at the outside).
    pub angle: f64,
    /// fork(vector-effects): pieces per radius the outline is cut into before it turns: more is smoother
    /// (UPSTREAM.md › Vector Effects test notes).
    pub resolution: f64,
}

impl Default for Twist {
    fn default() -> Self {
        Twist { angle: 90.0, resolution: 24.0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Repeat {
    /// "radial" | "grid" | "path" (along the guide shape).
    pub mode: String,
    /// Radial: copies around the circle, the original included.
    pub count: u32,
    /// Radial: the circle's radius; the original sits at its top.
    pub radius: f64,
    /// Radial: where the original's middle was when the effect was added.
    pub center: [f64; 2],
    /// Radial: turn each copy with the circle (else they only move).
    pub rotate: bool,
    pub cols: u32,
    pub rows: u32,
    /// Grid: from one copy to the next, px.
    pub spacing: [f64; 2],
    /// Along a path: the shape layer whose outline the copies follow (0 = the top shape of the
    /// Vector layer). Radial and Along a path use `count`; Along a path turns copies with the
    /// path when `rotate`.
    pub guide: u64,
}

impl Default for Repeat {
    fn default() -> Self {
        Repeat { mode: "radial".into(), count: 6, radius: 100.0, center: [0.0, 0.0], rotate: true, cols: 3, rows: 3, spacing: [100.0, 100.0], guide: 0 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lattice {
    /// Cells across and down (points: one more each way).
    pub cols: u32,
    pub rows: u32,
    /// "smooth" | "linear".
    pub mode: String,
    /// The grid's box before any point moved: [x0, y0, x1, y1].
    pub rect: [f64; 4],
    /// How far each point moved, row by row (top row first), px.
    pub points: Vec<[f64; 2]>,
}

impl Default for Lattice {
    fn default() -> Self {
        Lattice { cols: 3, rows: 3, mode: "smooth".into(), rect: [0.0, 0.0, 100.0, 100.0], points: Vec::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Blend {
    /// Shapes between each shape and the next.
    pub steps: u32,
}

impl Default for Blend {
    fn default() -> Self {
        Blend { steps: 5 }
    }
}

/// Where a fill pattern is big (dark) and small (light).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ramp {
    /// "none" | "linear" | "radial".
    pub ramp: String,
    /// Linear: the direction it gets lighter in, degrees.
    pub ramp_angle: f64,
    /// Smallest and largest size, % of the spacing.
    pub min: f64,
    pub max: f64,
    pub invert: bool,
}

impl Default for Ramp {
    fn default() -> Self {
        Ramp { ramp: "linear".into(), ramp_angle: 90.0, min: 10.0, max: 100.0, invert: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Halftone {
    /// "dots" | "squares" | "diamonds".
    pub pattern: String,
    pub spacing: f64,
    /// The grid's turn, degrees.
    pub angle: f64,
    #[serde(flatten)]
    pub ramp: Ramp,
    /// fork(vector-effects): which of the shape's paints become the pattern (UPSTREAM.md › Vector Effects test notes).
    #[serde(flatten)]
    pub on: Targets,
}

impl Default for Halftone {
    fn default() -> Self {
        Halftone { pattern: "dots".into(), spacing: 12.0, angle: 45.0, ramp: Ramp::default(), on: Targets::default() }
    }
}

/// fork(vector-effects): which of a shape's paints a fill pattern replaces: its fill area, its stroke's area, or
/// both; the other one is drawn as it is (UPSTREAM.md › Vector Effects test notes).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Targets {
    pub fill: bool,
    pub stroke: bool,
}

impl Default for Targets {
    fn default() -> Self {
        Targets { fill: true, stroke: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LineFill {
    pub spacing: f64,
    /// The lines' direction, degrees.
    pub angle: f64,
    /// How far the lines wave, px, and the length of one wave.
    pub wave: f64,
    pub wavelength: f64,
    #[serde(flatten)]
    pub ramp: Ramp,
    #[serde(flatten)]
    pub on: Targets,
}

impl Default for LineFill {
    fn default() -> Self {
        LineFill { spacing: 8.0, angle: 30.0, wave: 0.0, wavelength: 60.0, ramp: Ramp { min: 10.0, max: 90.0, ..Ramp::default() }, on: Targets::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scribble {
    /// Between strokes, px.
    pub spacing: f64,
    /// The strokes' direction, degrees.
    pub angle: f64,
    /// Stroke width, px.
    pub width: f64,
    /// How much each stroke strays, % of the spacing.
    pub variation: f64,
    /// How far strokes run past the edge before turning, px.
    pub overshoot: f64,
    /// Loopy curves instead of sharp turns.
    pub smooth: bool,
    pub seed: u32,
    #[serde(flatten)]
    pub on: Targets,
}

impl Default for Scribble {
    fn default() -> Self {
        Scribble { spacing: 8.0, angle: 30.0, width: 2.0, variation: 30.0, overshoot: 4.0, smooth: true, seed: 1, on: Targets::default() }
    }
}

/// One of this module's effects, as it runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Fx {
    Trim(Trim),
    Roughen(Roughen),
    Wave(Wave),
    Round(Round),
    Pucker(Pucker),
    Twist(Twist),
    Repeat(Repeat),
    Blend(Blend),
    Lattice(Lattice),
    Halftone(Halftone),
    Lines(LineFill),
    Scribble(Scribble),
    Copy(CopyShape),
}

fn fin(v: f64, lo: f64, hi: f64, def: f64) -> f64 {
    if v.is_finite() { v.clamp(lo, hi) } else { def }
}

fn ramp_safe(r: &mut Ramp) {
    if !matches!(r.ramp.as_str(), "none" | "linear" | "radial") {
        r.ramp = "linear".into();
    }
    r.ramp_angle = fin(r.ramp_angle, -3600.0, 3600.0, 90.0);
    r.min = fin(r.min, 0.0, 100.0, 10.0);
    r.max = fin(r.max, 0.0, 100.0, 100.0);
}

fn read<T: serde::de::DeserializeOwned + Default>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_default()
}

/// The settings of stage `command` with `params` (out-of-range values made safe), if it is one of
/// this module's.
pub fn parse(command: &str, params: &Value) -> Option<Fx> {
    Some(match command {
        TRIM => {
            let mut t: Trim = read(params);
            t.start = fin(t.start, 0.0, 100.0, 0.0);
            t.end = fin(t.end, 0.0, 100.0, 100.0);
            t.offset = fin(t.offset, -100_000.0, 100_000.0, 0.0);
            Fx::Trim(t)
        }
        ROUGHEN => {
            let mut r: Roughen = read(params);
            r.size = fin(r.size, 0.0, 5000.0, 0.0);
            r.detail = fin(r.detail, 0.5, 100.0, 10.0);
            Fx::Roughen(r)
        }
        WAVE => {
            let mut w: Wave = read(params);
            w.size = fin(w.size, -5000.0, 5000.0, 0.0);
            w.ridges = w.ridges.min(100);
            Fx::Wave(w)
        }
        ROUND => {
            let mut r: Round = read(params);
            r.radius = fin(r.radius, 0.0, 100_000.0, 0.0);
            Fx::Round(r)
        }
        PUCKER => {
            let mut p: Pucker = read(params);
            p.amount = fin(p.amount, -200.0, 200.0, 0.0);
            Fx::Pucker(p)
        }
        TWIST => {
            let mut t: Twist = read(params);
            t.angle = fin(t.angle, -3600.0, 3600.0, 0.0);
            t.resolution = fin(t.resolution, 2.0, 200.0, 24.0);
            Fx::Twist(t)
        }
        REPEAT => {
            let mut r: Repeat = read(params);
            if !matches!(r.mode.as_str(), "radial" | "grid" | "path") {
                r.mode = "radial".into();
            }
            r.count = r.count.clamp(1, 100);
            r.radius = fin(r.radius, -1e6, 1e6, 100.0);
            if !r.center.iter().all(|v| v.is_finite() && v.abs() < 1e7) {
                r.center = [0.0, 0.0];
            }
            r.cols = r.cols.clamp(1, 50);
            r.rows = r.rows.clamp(1, 50);
            for s in &mut r.spacing {
                *s = fin(*s, -1e6, 1e6, 100.0);
            }
            Fx::Repeat(r)
        }
        BLEND => {
            let mut b: Blend = read(params);
            b.steps = b.steps.clamp(1, 500);
            Fx::Blend(b)
        }
        LATTICE => Fx::Lattice(lattice_safe(read(params))),
        COPY => {
            let mut c: CopyShape = read(params);
            if !matches!(c.sample.as_str(), "fill" | "stroke" | "both") {
                c.sample = "both".into();
            }
            if !matches!(c.appearance.as_str(), "effects" | "original") {
                c.appearance = "effects".into();
            }
            if !matches!(c.position.as_str(), "center" | "source") {
                c.position = "center".into();
            }
            Fx::Copy(c)
        }
        HALFTONE => {
            let mut h: Halftone = read(params);
            if !matches!(h.pattern.as_str(), "dots" | "squares" | "diamonds") {
                h.pattern = "dots".into();
            }
            h.spacing = fin(h.spacing, 2.0, 2000.0, 12.0);
            h.angle = fin(h.angle, -3600.0, 3600.0, 45.0);
            ramp_safe(&mut h.ramp);
            Fx::Halftone(h)
        }
        LINES => {
            let mut l: LineFill = read(params);
            l.spacing = fin(l.spacing, 2.0, 2000.0, 8.0);
            l.angle = fin(l.angle, -3600.0, 3600.0, 30.0);
            l.wave = fin(l.wave, 0.0, 2000.0, 0.0);
            l.wavelength = fin(l.wavelength, 4.0, 100_000.0, 60.0);
            ramp_safe(&mut l.ramp);
            Fx::Lines(l)
        }
        SCRIBBLE => {
            let mut s: Scribble = read(params);
            s.spacing = fin(s.spacing, 2.0, 2000.0, 8.0);
            s.angle = fin(s.angle, -3600.0, 3600.0, 30.0);
            s.width = fin(s.width, 0.1, 1000.0, 2.0);
            s.variation = fin(s.variation, 0.0, 100.0, 30.0);
            s.overshoot = fin(s.overshoot, 0.0, 2000.0, 4.0);
            Fx::Scribble(s)
        }
        _ => return None,
    })
}

/// `l` made safe: sizes in range, a box with area, one offset per point.
pub fn lattice_safe(mut l: Lattice) -> Lattice {
    l.cols = l.cols.clamp(1, 16);
    l.rows = l.rows.clamp(1, 16);
    if !matches!(l.mode.as_str(), "smooth" | "linear") {
        l.mode = "smooth".into();
    }
    if !l.rect.iter().all(|v| v.is_finite() && v.abs() < 1e7) {
        l.rect = [0.0, 0.0, 100.0, 100.0];
    }
    if l.rect[2] - l.rect[0] < 1e-3 {
        l.rect[2] = l.rect[0] + 1.0;
    }
    if l.rect[3] - l.rect[1] < 1e-3 {
        l.rect[3] = l.rect[1] + 1.0;
    }
    let n = ((l.cols + 1) * (l.rows + 1)) as usize;
    l.points.resize(n, [0.0, 0.0]);
    for p in &mut l.points {
        if !p.iter().all(|v| v.is_finite() && v.abs() < 1e7) {
            *p = [0.0, 0.0];
        }
    }
    l
}

impl Fx {
    pub fn does_something(&self) -> bool {
        match self {
            Fx::Trim(t) => t.start > 0.0 || t.end < 100.0,
            Fx::Roughen(r) => r.size > 0.0,
            Fx::Wave(w) => w.size != 0.0,
            Fx::Round(r) => r.radius > 0.0,
            Fx::Pucker(p) => p.amount != 0.0,
            Fx::Twist(t) => t.angle != 0.0,
            Fx::Repeat(r) => match r.mode.as_str() {
                "grid" => r.cols * r.rows > 1,
                "path" => true,
                _ => r.count > 1,
            },
            Fx::Blend(_) => true,
            Fx::Lattice(l) => l.points.iter().any(|p| p[0] != 0.0 || p[1] != 0.0),
            Fx::Halftone(_) | Fx::Lines(_) | Fx::Scribble(_) => true,
            Fx::Copy(c) => c.source != 0,
        }
    }

    /// The settings as stage params.
    pub fn to_value(&self) -> Value {
        match self {
            Fx::Trim(v) => serde_json::to_value(v),
            Fx::Roughen(v) => serde_json::to_value(v),
            Fx::Wave(v) => serde_json::to_value(v),
            Fx::Round(v) => serde_json::to_value(v),
            Fx::Pucker(v) => serde_json::to_value(v),
            Fx::Twist(v) => serde_json::to_value(v),
            Fx::Repeat(v) => serde_json::to_value(v),
            Fx::Blend(v) => serde_json::to_value(v),
            Fx::Lattice(v) => serde_json::to_value(v),
            Fx::Halftone(v) => serde_json::to_value(v),
            Fx::Lines(v) => serde_json::to_value(v),
            Fx::Scribble(v) => serde_json::to_value(v),
            Fx::Copy(v) => serde_json::to_value(v),
        }
        .unwrap_or(Value::Null)
    }
}

/// The default settings of `command`, for a new stage on shapes inside `bounds` ([x0, y0, x1, y1]).
pub fn defaults(command: &str, bounds: [f64; 4]) -> Option<Value> {
    let (w, h) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
    let mid = [(bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0];
    let v = match command {
        REPEAT => {
            let r = Repeat {
                center: mid,
                radius: (w.max(h) * 0.9).max(20.0).round(),
                spacing: [(w + 20.0).round().max(10.0), (h + 20.0).round().max(10.0)],
                ..Repeat::default()
            };
            serde_json::to_value(r)
        }
        LATTICE => serde_json::to_value(lattice_safe(Lattice { rect: bounds, ..Lattice::default() })),
        _ => return parse(command, &Value::Object(Default::default())).map(|f| f.to_value()),
    };
    v.ok()
}

/// fork(vector-effects): for a fill pattern (Halftone, Line Fill, Scribble Fill), which paints it replaces.
pub fn pattern_targets(fx: &Fx) -> Option<&Targets> {
    match fx {
        Fx::Halftone(h) => Some(&h.on),
        Fx::Lines(l) => Some(&l.on),
        Fx::Scribble(s) => Some(&s.on),
        _ => None,
    }
}

/// fork(vector-effects): fill pattern `fx` in `area`.
pub fn pattern_in(fx: &Fx, area: &PathData) -> PathData {
    one(fx, area)
}

/// Whether `fx` is a Repeat along a path (it needs a guide, and the guide only guides).
pub fn along_path(fx: &Fx) -> Option<&Repeat> {
    match fx {
        Fx::Repeat(r) if r.mode == "path" => Some(r),
        _ => None,
    }
}

/// What `fx` makes of `geoms`; `area`: they are filled areas (fills need one); `guide`: the
/// outline Repeat along a path follows. Blend is run by `hr_vector_fx`.
pub fn apply(fx: &Fx, geoms: Vec<PathData>, area: bool, guide: Option<&PathData>) -> Vec<PathData> {
    match fx {
        Fx::Repeat(r) if r.mode == "path" => match guide {
            Some(g) => repeat_path(r, &geoms, g),
            None => geoms,
        },
        Fx::Repeat(r) => repeat(r, geoms),
        Fx::Blend(_) | Fx::Copy(_) => geoms,
        Fx::Halftone(_) | Fx::Lines(_) | Fx::Scribble(_) if !area => geoms,
        _ => geoms.iter().map(|g| one(fx, g)).collect(),
    }
}

fn one(fx: &Fx, g: &PathData) -> PathData {
    match fx {
        Fx::Trim(t) => trim(g, t),
        Fx::Roughen(r) => roughen(g, r),
        Fx::Wave(w) => wave(g, w),
        Fx::Round(r) => {
            let n: usize = g.subpaths.iter().map(|sp| sp.anchors.len()).sum();
            vectorcraft_geom::corners::cut_corners(g, &vec![r.radius; n], &[]).0
        }
        Fx::Pucker(p) => pucker(g, p),
        Fx::Twist(t) => twist(g, t),
        Fx::Lattice(l) => lattice(g, l),
        Fx::Halftone(h) => halftone(g, h),
        Fx::Lines(l) => line_fill(g, l),
        Fx::Scribble(s) => scribble(g, s),
        Fx::Repeat(_) | Fx::Blend(_) | Fx::Copy(_) => g.clone(),
    }
}

// ---- Curves ----

/// Segment `i` of `sp` as a cubic; a straight one gets handles at a third and two thirds, so a
/// change of its middle bends it.
fn seg(sp: &SubPath, i: usize) -> Option<CubicBez> {
    let n = sp.anchors.len();
    if n == 0 {
        return None;
    }
    let a = sp.anchors.get(i % n)?;
    let b = sp.anchors.get((i + 1) % n)?;
    let mut c = CubicBez::new(a.p, a.h_out, b.h_in, b.p);
    if c.p1 == c.p0 && c.p2 == c.p3 {
        c.p1 = c.p0.lerp(c.p3, 1.0 / 3.0);
        c.p2 = c.p0.lerp(c.p3, 2.0 / 3.0);
    }
    Some(c)
}

fn cubics(sp: &SubPath) -> Vec<CubicBez> {
    (0..sp.segment_count()).filter_map(|i| seg(sp, i)).collect()
}

/// A subpath from a chain of cubics.
fn from_cubics(cs: &[CubicBez], closed: bool) -> SubPath {
    if cs.is_empty() {
        return SubPath::default();
    }
    let n = cs.len();
    let mut anchors: Vec<Anchor> = Vec::with_capacity(n + 1);
    for (k, c) in cs.iter().enumerate() {
        let h_in = if k > 0 {
            cs.get(k - 1).map_or(c.p0, |p| p.p2)
        } else if closed {
            cs.last().map_or(c.p0, |p| p.p2)
        } else {
            c.p0
        };
        anchors.push(Anchor { p: c.p0, h_in, h_out: c.p1, kind: AnchorKind::Corner });
    }
    if !closed && let Some(last) = cs.last() {
        anchors.push(Anchor { p: last.p3, h_in: last.p2, h_out: last.p3, kind: AnchorKind::Corner });
    }
    SubPath::new(anchors, closed)
}

fn len(c: &CubicBez) -> f64 {
    let l = c.arclen(ACC);
    if l.is_finite() { l } else { 0.0 }
}

/// The parameter at length `s` along `c` (of length `l`).
fn t_at(c: &CubicBez, s: f64, l: f64) -> f64 {
    if l <= 1e-9 {
        return 0.0;
    }
    let t = c.inv_arclen(s.clamp(0.0, l), ACC);
    if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 }
}

/// `sp`'s cubics, each split so no piece is longer than `max_len` (within the point budget).
fn densified(sp: &SubPath, max_len: f64) -> Vec<CubicBez> {
    let cs = cubics(sp);
    let lens: Vec<f64> = cs.iter().map(len).collect();
    let total: f64 = lens.iter().sum();
    let max_len = max_len.max(total / MAX_POINTS as f64).max(0.25);
    let mut out = Vec::new();
    for (c, l) in cs.iter().zip(lens) {
        let k = ((l / max_len).ceil() as usize).clamp(1, 256);
        for j in 0..k {
            out.push(c.subsegment((j as f64 / k as f64)..((j + 1) as f64 / k as f64)));
        }
    }
    out
}

fn map_cubic(c: &CubicBez, f: &dyn Fn(Point) -> Point) -> CubicBez {
    CubicBez::new(f(c.p0), f(c.p1), f(c.p2), f(c.p3))
}

/// Smooth anchors through `pts` (Catmull-Rom).
fn smooth_through(pts: &[Point], closed: bool) -> SubPath {
    let n = pts.len();
    let get = |i: isize| -> Point {
        let i = if closed { i.rem_euclid(n as isize) } else { i.clamp(0, n as isize - 1) };
        pts.get(i as usize).copied().unwrap_or_default()
    };
    let anchors = (0..n as isize)
        .map(|i| {
            let p = get(i);
            let d = (get(i + 1) - get(i - 1)) / 6.0;
            let ends = !closed && (i == 0 || i == n as isize - 1);
            let (h_in, h_out) = if ends { if i == 0 { (p, p + (get(1) - p) / 3.0) } else { (p - (p - get(i - 1)) / 3.0, p) } } else { (p - d, p + d) };
            Anchor { p, h_in, h_out, kind: if ends { AnchorKind::Corner } else { AnchorKind::Smooth } }
        })
        .collect();
    SubPath::new(anchors, closed)
}

fn bounds(g: &PathData) -> Option<[f64; 4]> {
    let r = g.bounds()?;
    let b = [r.x0, r.y0, r.x1, r.y1];
    b.iter().all(|v| v.is_finite()).then_some(b)
}

fn rand2(seed: u32, a: usize, b: usize) -> (f64, f64) {
    let mut x =
        u64::from(seed).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (a as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ (b as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    let mut next = || {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    };
    (next(), next())
}

// ---- Trim Path ----

/// The part of `cs` (lengths `lens`) from length `a` to `b`.
fn part(cs: &[CubicBez], lens: &[f64], a: f64, b: f64) -> Vec<CubicBez> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for (c, l) in cs.iter().zip(lens) {
        let (s0, s1) = (at, at + l);
        at = s1;
        if s1 <= a || s0 >= b || *l <= 1e-9 {
            continue;
        }
        let t0 = if a > s0 { t_at(c, a - s0, *l) } else { 0.0 };
        let t1 = if b < s1 { t_at(c, b - s0, *l) } else { 1.0 };
        if t1 > t0 {
            out.push(c.subsegment(t0..t1));
        }
    }
    out
}

fn trim(g: &PathData, t: &Trim) -> PathData {
    let (mut a, mut b) = (t.start.min(t.end) / 100.0, t.start.max(t.end) / 100.0);
    if b - a <= 1e-9 {
        return PathData::default();
    }
    let shift = (t.offset / 100.0).rem_euclid(1.0);
    a += shift;
    b += shift;
    let full = b - a >= 1.0 - 1e-9;
    let subs: Vec<(Vec<CubicBez>, Vec<f64>, bool)> = g
        .subpaths
        .iter()
        .map(|sp| {
            let cs = cubics(sp);
            let lens: Vec<f64> = cs.iter().map(len).collect();
            (cs, lens, sp.closed)
        })
        .collect();
    let mut out: Vec<SubPath> = Vec::new();
    // The visible lengths of a run `total` long: [a, b] of it, wrapped round past its end.
    let spans = |total: f64| -> Vec<(f64, f64)> {
        let (x, y) = (a * total, b * total);
        if y <= total { vec![(x, y)] } else { vec![(x.min(total), total), (0.0, (y - total).min(total))] }
    };
    if t.individually || g.subpaths.len() == 1 {
        for (i, (cs, lens, closed)) in subs.iter().enumerate() {
            if full {
                if let Some(sp) = g.subpaths.get(i) {
                    out.push(sp.clone());
                }
                continue;
            }
            let total: f64 = lens.iter().sum();
            let sp_spans = spans(total);
            let mut pieces: Vec<Vec<CubicBez>> = sp_spans.iter().map(|(x, y)| part(cs, lens, *x, *y)).filter(|p| !p.is_empty()).collect();
            // A closed path's piece that runs over its start is one piece.
            if *closed && pieces.len() == 2 {
                let first = pieces.remove(0);
                if let Some(second) = pieces.first_mut() {
                    second.extend(first);
                }
            }
            out.extend(pieces.iter().map(|p| from_cubics(p, false)));
        }
        return PathData::new(out);
    }
    if full {
        return g.clone();
    }
    let total: f64 = subs.iter().map(|(_, l, _)| l.iter().sum::<f64>()).sum();
    trim_run(g, t, 0.0, total)
}

/// The length of every subpath of `g` together.
pub fn path_length(g: &PathData) -> f64 {
    g.subpaths.iter().flat_map(|sp| cubics(sp).iter().map(len).collect::<Vec<_>>()).sum()
}

/// fork(vector-effects): Trim Path over one long run made of several shapes (UPSTREAM.md › Vector Effects test
/// notes): `g` is the part of the run that starts `before` px in, of a run `total` px long; the
/// result is what of `g` the start, end and offset leave visible.
pub fn trim_run(g: &PathData, t: &Trim, before: f64, total: f64) -> PathData {
    let (mut a, mut b) = (t.start.min(t.end) / 100.0, t.start.max(t.end) / 100.0);
    if b - a <= 1e-9 || total <= 1e-9 || !total.is_finite() || !before.is_finite() {
        return PathData::default();
    }
    if b - a >= 1.0 - 1e-9 {
        return g.clone();
    }
    let shift = (t.offset / 100.0).rem_euclid(1.0);
    a += shift;
    b += shift;
    let spans = |total: f64| -> Vec<(f64, f64)> {
        let (x, y) = (a * total, b * total);
        if y <= total { vec![(x, y)] } else { vec![(x.min(total), total), (0.0, (y - total).min(total))] }
    };
    let subs: Vec<(Vec<CubicBez>, Vec<f64>)> = g
        .subpaths
        .iter()
        .map(|sp| {
            let cs = cubics(sp);
            let lens: Vec<f64> = cs.iter().map(len).collect();
            (cs, lens)
        })
        .collect();
    let mut out: Vec<SubPath> = Vec::new();
    let mut start = before;
    for (cs, lens) in &subs {
        let own: f64 = lens.iter().sum();
        for (x, y) in spans(total) {
            let (lo, hi) = ((x - start).max(0.0), (y - start).min(own));
            if hi > lo {
                let p = part(cs, lens, lo, hi);
                if !p.is_empty() {
                    out.push(from_cubics(&p, false));
                }
            }
        }
        start += own;
    }
    PathData::new(out)
}

// ---- Roughen and Zig Zag ----

/// Points along `sp` every `step` px (its anchors among them), and whether each is an anchor.
fn samples(sp: &SubPath, per: impl Fn(&CubicBez, f64) -> usize) -> Vec<(Point, kurbo::Vec2)> {
    let cs = cubics(sp);
    let mut out = Vec::new();
    for c in &cs {
        let l = len(c);
        let k = per(c, l).max(1);
        for j in 0..k {
            let t = t_at(c, l * j as f64 / k as f64, l);
            out.push((c.eval(t), dir(c, t)));
        }
        if out.len() > MAX_POINTS {
            break;
        }
    }
    if !sp.closed
        && let Some(c) = cs.last()
    {
        out.push((c.p3, dir(c, 1.0)));
    }
    out
}

/// The unit direction of `c` at `t`.
fn dir(c: &CubicBez, t: f64) -> kurbo::Vec2 {
    let d = c.deriv().eval(t).to_vec2();
    let d = if d.hypot() > 1e-9 { d } else { c.p3 - c.p0 };
    let h = d.hypot();
    if h > 1e-9 { d / h } else { kurbo::Vec2::new(1.0, 0.0) }
}

fn rebuilt(pts: Vec<Point>, closed: bool, smooth: bool) -> SubPath {
    if smooth { smooth_through(&pts, closed) } else { SubPath::polyline(&pts, closed) }
}

fn roughen(g: &PathData, r: &Roughen) -> PathData {
    let step = 100.0 / r.detail;
    let subs = g
        .subpaths
        .iter()
        .enumerate()
        .map(|(si, sp)| {
            let pts: Vec<Point> = samples(sp, |_, l| (l / step).ceil() as usize)
                .into_iter()
                .enumerate()
                .map(|(i, (p, _))| {
                    let (dx, dy) = rand2(r.seed, si, i);
                    Point::new(p.x + dx * r.size, p.y + dy * r.size)
                })
                .collect();
            rebuilt(pts, sp.closed, r.smooth)
        })
        .collect();
    PathData::new(subs)
}

fn wave(g: &PathData, w: &Wave) -> PathData {
    let per = w.ridges as usize + 1;
    let subs = g
        .subpaths
        .iter()
        .map(|sp| {
            let pts: Vec<Point> = samples(sp, |_, _| per)
                .into_iter()
                .enumerate()
                .map(|(i, (p, d))| {
                    let n = kurbo::Vec2::new(-d.y, d.x);
                    let s = if i % 2 == 0 { w.size } else { -w.size };
                    p + n * s
                })
                .collect();
            rebuilt(pts, sp.closed, w.smooth)
        })
        .collect();
    PathData::new(subs)
}

// ---- Pucker & Bloat, Twist ----

fn pucker(g: &PathData, p: &Pucker) -> PathData {
    let Some(b) = bounds(g) else { return g.clone() };
    let c = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let a = p.amount / 100.0;
    let (fa, fh) = (1.0 - a / 2.0, 1.0 + a / 2.0);
    let scale = |q: Point, f: f64| c + (q - c) * f;
    let subs = g
        .subpaths
        .iter()
        .map(|sp| {
            let cs: Vec<CubicBez> = cubics(sp).iter().map(|k| CubicBez::new(scale(k.p0, fa), scale(k.p1, fh), scale(k.p2, fh), scale(k.p3, fa))).collect();
            from_cubics(&cs, sp.closed)
        })
        .collect();
    PathData::new(subs)
}

fn twist(g: &PathData, t: &Twist) -> PathData {
    let Some(b) = bounds(g) else { return g.clone() };
    let c = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let r = ((b[2] - b[0]).hypot(b[3] - b[1]) / 2.0).max(1e-6);
    let angle = t.angle.to_radians();
    let f = move |q: Point| {
        let d = q - c;
        let th = angle * (1.0 - d.hypot() / r).max(0.0);
        let (s, co) = th.sin_cos();
        c + kurbo::Vec2::new(d.x * co - d.y * s, d.x * s + d.y * co)
    };
    let subs = g.subpaths.iter().map(|sp| from_cubics(&densified(sp, r / t.resolution.clamp(2.0, 200.0)).iter().map(|k| map_cubic(k, &f)).collect::<Vec<_>>(), sp.closed)).collect();
    PathData::new(subs)
}

// ---- Repeat ----

fn map_pd(g: &PathData, f: &dyn Fn(Point) -> Point) -> PathData {
    PathData::new(
        g.subpaths
            .iter()
            .map(|sp| SubPath::new(sp.anchors.iter().map(|a| Anchor { p: f(a.p), h_in: f(a.h_in), h_out: f(a.h_out), kind: a.kind }).collect(), sp.closed))
            .collect(),
    )
}

fn repeat(r: &Repeat, geoms: Vec<PathData>) -> Vec<PathData> {
    let mut out = geoms.clone();
    if r.mode == "grid" {
        for j in 0..r.rows {
            for i in 0..r.cols {
                if i == 0 && j == 0 {
                    continue;
                }
                let d = kurbo::Vec2::new(f64::from(i) * r.spacing[0], f64::from(j) * r.spacing[1]);
                out.extend(geoms.iter().map(|g| map_pd(g, &|q| q + d)));
            }
        }
        return out;
    }
    let ring = Point::new(r.center[0], r.center[1] + r.radius);
    let top = Point::new(r.center[0], r.center[1]);
    for k in 1..r.count {
        let th = std::f64::consts::TAU * f64::from(k) / f64::from(r.count);
        let (s, c) = th.sin_cos();
        let turn = move |q: Point| {
            let d = q - ring;
            ring + kurbo::Vec2::new(d.x * c - d.y * s, d.x * s + d.y * c)
        };
        if r.rotate {
            out.extend(geoms.iter().map(|g| map_pd(g, &turn)));
        } else {
            let d = turn(top) - top;
            out.extend(geoms.iter().map(|g| map_pd(g, &|q| q + d)));
        }
    }
    out
}

/// Where along a run of cubics (lengths `lens`) the point `s` (0..1 of its length) is, and the
/// direction there.
fn along(cs: &[CubicBez], lens: &[f64], s: f64) -> Option<(Point, kurbo::Vec2)> {
    let total: f64 = lens.iter().sum();
    let mut at = (s * total).clamp(0.0, total);
    let last = cs.len().checked_sub(1)?;
    for (i, (c, l)) in cs.iter().zip(lens).enumerate() {
        if at <= *l || i == last {
            let t = t_at(c, at, *l);
            return Some((c.eval(t), dir(c, t)));
        }
        at -= l;
    }
    None
}

/// Copies of `geoms` spread along `guide`, each centred on it, turned with it when `rotate`.
fn repeat_path(r: &Repeat, geoms: &[PathData], guide: &PathData) -> Vec<PathData> {
    let Some(sp) = guide.subpaths.iter().find(|sp| sp.segment_count() > 0) else { return geoms.to_vec() };
    let cs = cubics(sp);
    let lens: Vec<f64> = cs.iter().map(len).collect();
    if lens.iter().sum::<f64>() <= 1e-6 {
        return geoms.to_vec();
    }
    let all = PathData::new(geoms.iter().flat_map(|g| g.subpaths.iter().cloned()).collect());
    let Some(b) = bounds(&all) else { return geoms.to_vec() };
    let c = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let n = r.count.max(1);
    let mut out = Vec::new();
    for k in 0..n {
        let s = if sp.closed {
            f64::from(k) / f64::from(n)
        } else if n == 1 {
            0.5
        } else {
            f64::from(k) / f64::from(n - 1)
        };
        let Some((p, d)) = along(&cs, &lens, s) else { continue };
        let (sn, co) = if r.rotate { (d.y, d.x) } else { (0.0, 1.0) };
        let place = move |q: Point| {
            let v = q - c;
            p + kurbo::Vec2::new(v.x * co - v.y * sn, v.x * sn + v.y * co)
        };
        out.extend(geoms.iter().map(|g| map_pd(g, &place)));
    }
    out
}

// ---- Blend ----

/// `n` points evenly along `sp` (a closed one without repeating its start).
fn resample(sp: &SubPath, n: usize) -> Vec<Point> {
    let cs = cubics(sp);
    let lens: Vec<f64> = cs.iter().map(len).collect();
    let Some(first) = sp.anchors.first() else { return Vec::new() };
    if cs.is_empty() || lens.iter().sum::<f64>() <= 1e-9 {
        return vec![first.p; n];
    }
    let div = if sp.closed { n } else { n.saturating_sub(1).max(1) };
    (0..n).filter_map(|k| along(&cs, &lens, k as f64 / div as f64).map(|(p, _)| p)).collect()
}

fn signed_area(pts: &[Point]) -> f64 {
    let n = pts.len();
    let next = pts.iter().cycle().skip(1);
    pts.iter().zip(next).take(n).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0
}

/// `b` turned round and started where it best follows `a` point by point.
fn matched(a: &[Point], mut b: Vec<Point>, closed: bool) -> Vec<Point> {
    let n = a.len().min(b.len());
    if n < 2 {
        return b;
    }
    let pt = |v: &[Point], i: usize| v.get(i % n).copied().unwrap_or_default();
    if !closed {
        let straight = pt(a, 0).distance(pt(&b, 0)) + pt(a, n - 1).distance(pt(&b, n - 1));
        let back = pt(a, 0).distance(pt(&b, n - 1)) + pt(a, n - 1).distance(pt(&b, 0));
        if back < straight {
            b.reverse();
        }
        return b;
    }
    if (signed_area(a) > 0.0) != (signed_area(&b) > 0.0) {
        b.reverse();
    }
    let cost = |b: &[Point], s: usize| -> f64 { (0..n).map(|j| (pt(a, j) - pt(b, j + s)).hypot2()).sum() };
    let step = (n / 64).max(1);
    let mut best = (0, f64::MAX);
    for s in (0..n).step_by(step) {
        let c = cost(&b, s);
        if c < best.1 {
            best = (s, c);
        }
    }
    let lo = best.0 + n - step;
    for s in lo..lo + 2 * step {
        let c = cost(&b, s % n);
        if c < best.1 {
            best = (s % n, c);
        }
    }
    let shift = best.0 % b.len().max(1);
    b.rotate_left(shift);
    b
}

/// The `steps` shapes between `a` and `b`, each with how far along it is (0..1, ends left out).
pub fn blend_paths(a: &PathData, b: &PathData, steps: u32) -> Vec<(PathData, f64)> {
    let m = a.subpaths.len().max(b.subpaths.len()).min(64);
    let (Some(ba), Some(bb)) = (bounds(a), bounds(b)) else { return Vec::new() };
    if m == 0 {
        return Vec::new();
    }
    let mid = |r: [f64; 4]| Point::new((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    let budget = (MAX_POINTS / m / (steps as usize).max(1)).clamp(8, 400);
    let pairs: Vec<(Vec<Point>, Vec<Point>, bool)> = (0..m)
        .map(|i| {
            let (sa, sb) = (a.subpaths.get(i), b.subpaths.get(i));
            let la: f64 = sa.map_or(0.0, |sp| cubics(sp).iter().map(len).sum());
            let lb: f64 = sb.map_or(0.0, |sp| cubics(sp).iter().map(len).sum());
            let n = ((la.max(lb) / 2.0) as usize).clamp(8, budget);
            let closed = sa.is_none_or(|sp| sp.closed) && sb.is_none_or(|sp| sp.closed);
            let pa = sa.map_or_else(|| vec![mid(bb); n], |sp| resample(sp, n));
            let pb = sb.map_or_else(|| vec![mid(ba); n], |sp| resample(sp, n));
            let pb = matched(&pa, pb, closed);
            (pa, pb, closed)
        })
        .collect();
    (1..=steps)
        .map(|k| {
            let t = f64::from(k) / f64::from(steps + 1);
            let subs =
                pairs.iter().map(|(pa, pb, closed)| SubPath::polyline(&pa.iter().zip(pb).map(|(p, q)| p.lerp(*q, t)).collect::<Vec<_>>(), *closed)).collect();
            (PathData::new(subs), t)
        })
        .collect()
}

// ---- Lattice Warp ----

fn cr(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [(-t3 + 2.0 * t2 - t) / 2.0, (3.0 * t3 - 5.0 * t2 + 2.0) / 2.0, (-3.0 * t3 + 4.0 * t2 + t) / 2.0, (t3 - t2) / 2.0]
}

/// How far the lattice moves the point at grid position (`u`, `v`) (cells; clamped to the grid).
fn displacement(l: &Lattice, u: f64, v: f64) -> [f64; 2] {
    let (cols, rows) = (l.cols as usize, l.rows as usize);
    let u = if u.is_finite() { u.clamp(0.0, cols as f64) } else { 0.0 };
    let v = if v.is_finite() { v.clamp(0.0, rows as f64) } else { 0.0 };
    let at = |i: isize, j: isize| -> [f64; 2] {
        let i = i.clamp(0, cols as isize) as usize;
        let j = j.clamp(0, rows as isize) as usize;
        l.points.get(j * (cols + 1) + i).copied().unwrap_or([0.0, 0.0])
    };
    let i0 = (u.floor() as usize).min(cols.saturating_sub(1)) as isize;
    let j0 = (v.floor() as usize).min(rows.saturating_sub(1)) as isize;
    let (fu, fv) = (u - i0 as f64, v - j0 as f64);
    let mut d = [0.0, 0.0];
    if l.mode == "linear" {
        for (dj, wv) in [(0, 1.0 - fv), (1, fv)] {
            for (di, wu) in [(0, 1.0 - fu), (1, fu)] {
                let p = at(i0 + di, j0 + dj);
                d[0] += wu * wv * p[0];
                d[1] += wu * wv * p[1];
            }
        }
        return d;
    }
    let (wu, wv) = (cr(fu), cr(fv));
    for (b, wb) in wv.iter().enumerate() {
        for (a, wa) in wu.iter().enumerate() {
            let p = at(i0 + a as isize - 1, j0 + b as isize - 1);
            d[0] += wa * wb * p[0];
            d[1] += wa * wb * p[1];
        }
    }
    d
}

/// Where the lattice moves document point `q`.
pub fn lattice_point(l: &Lattice, q: [f64; 2]) -> [f64; 2] {
    let (w, h) = (l.rect[2] - l.rect[0], l.rect[3] - l.rect[1]);
    let u = (q[0] - l.rect[0]) / w * f64::from(l.cols);
    let v = (q[1] - l.rect[1]) / h * f64::from(l.rows);
    let d = displacement(l, u, v);
    [q[0] + d[0], q[1] + d[1]]
}

/// Where each lattice point is now (row by row), for drawing the grid.
pub fn lattice_grid(l: &Lattice) -> Vec<[f64; 2]> {
    let (w, h) = (l.rect[2] - l.rect[0], l.rect[3] - l.rect[1]);
    let mut out = Vec::new();
    for j in 0..=l.rows {
        for i in 0..=l.cols {
            let base = [l.rect[0] + w * f64::from(i) / f64::from(l.cols), l.rect[1] + h * f64::from(j) / f64::from(l.rows)];
            let d = l.points.get((j * (l.cols + 1) + i) as usize).copied().unwrap_or([0.0, 0.0]);
            out.push([base[0] + d[0], base[1] + d[1]]);
        }
    }
    out
}

/// The offsets for a lattice of `cols` × `rows` cells that bends the shapes as `l` does now.
pub fn lattice_resampled(l: &Lattice, cols: u32, rows: u32) -> Vec<[f64; 2]> {
    let (cols, rows) = (cols.clamp(1, 16), rows.clamp(1, 16));
    let mut out = Vec::new();
    for j in 0..=rows {
        for i in 0..=cols {
            out.push(displacement(l, f64::from(i) / f64::from(cols) * f64::from(l.cols), f64::from(j) / f64::from(rows) * f64::from(l.rows)));
        }
    }
    out
}

/// The lattice presets: (id, label).
pub const LATTICE_PRESETS: [(&str, &str); 8] =
    [("arc", "Arc"), ("arch", "Arch"), ("bulge", "Bulge"), ("squeeze", "Squeeze"), ("flag", "Flag"), ("wave", "Wave"), ("fish", "Fish"), ("rise", "Rise")];

/// The offsets of preset `preset` with strength `bend` (−1 to 1) for a lattice of `l`'s size.
pub fn lattice_preset(l: &Lattice, preset: &str, bend: f64) -> Vec<[f64; 2]> {
    let (w, h) = (l.rect[2] - l.rect[0], l.rect[3] - l.rect[1]);
    let b = fin(bend, -1.0, 1.0, 0.5);
    let mut out = Vec::new();
    for j in 0..=l.rows {
        for i in 0..=l.cols {
            let s = f64::from(i) / f64::from(l.cols);
            let t = f64::from(j) / f64::from(l.rows);
            let (x, y) = (2.0 * s - 1.0, 2.0 * t - 1.0);
            let pi = std::f64::consts::PI;
            let d = match preset {
                "arc" => [0.0, -b * h * 0.5 * (1.0 - x * x)],
                "arch" => [0.0, -b * h * 0.5 * (1.0 - x * x) * (1.0 - t * 0.5)],
                "bulge" => [b * w * 0.25 * x * (1.0 - y * y), b * h * 0.25 * y * (1.0 - x * x)],
                "squeeze" => [-b * w * 0.25 * x * (1.0 - y * y), 0.0],
                "flag" => [0.0, b * h * 0.2 * (2.0 * pi * s).sin() * s],
                "wave" => [0.0, b * h * 0.2 * (2.0 * pi * s).sin()],
                "fish" => [0.0, b * h * 0.35 * y * ((pi * s).sin() - 0.6 * s)],
                "rise" => [0.0, -b * h * 0.3 * (pi * (s - 0.5)).sin()],
                _ => [0.0, 0.0],
            };
            out.push(d);
        }
    }
    out
}

fn lattice(g: &PathData, l: &Lattice) -> PathData {
    let cell = ((l.rect[2] - l.rect[0]) / f64::from(l.cols)).min((l.rect[3] - l.rect[1]) / f64::from(l.rows));
    let f = |q: Point| {
        let r = lattice_point(l, [q.x, q.y]);
        Point::new(r[0], r[1])
    };
    let subs = g
        .subpaths
        .iter()
        .map(|sp| from_cubics(&densified(sp, (cell / 4.0).max(0.5)).iter().map(|k| map_cubic(k, &f)).collect::<Vec<_>>(), sp.closed))
        .collect();
    PathData::new(subs)
}

// ---- Fills ----

/// The pattern's frame: unit vectors along and across, and the box's extent in them.
struct Frame {
    u: kurbo::Vec2,
    v: kurbo::Vec2,
    origin: Point,
    umin: f64,
    umax: f64,
    vmin: f64,
    vmax: f64,
}

fn frame(b: [f64; 4], angle: f64) -> Frame {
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

/// The size at `q` (fraction of the spacing) under `r` over a box `b`.
fn tone(r: &Ramp, b: [f64; 4], q: Point) -> f64 {
    // fork(vector-effects): Even is one size (its one slider sets both ends) (UPSTREAM.md › Vector Effects test notes).
    if r.ramp == "none" {
        return r.max / 100.0;
    }
    let c = Point::new((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let t = match r.ramp.as_str() {
        "none" => 1.0,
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

fn clipped(pattern: &PathData, area: &PathData) -> PathData {
    if pattern.is_empty() {
        return PathData::default();
    }
    po::try_boolean(pattern, FillRule::NonZero, area, FillRule::NonZero, po::BoolOp::Intersect, po::DEFAULT_PRECISION).unwrap_or_default()
}

fn halftone(area: &PathData, h: &Halftone) -> PathData {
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
            let size = tone(&h.ramp, b, q) * s;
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

fn circle(c: Point, r: f64) -> SubPath {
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

fn line_fill(area: &PathData, l: &LineFill) -> PathData {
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
            let w = tone(&l.ramp, b, f.at(pu, pv + off)) * s;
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

fn scribble(area: &PathData, s: &Scribble) -> PathData {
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

#[cfg(test)]
#[path = "hr_vector_fx_more_tests.rs"]
mod tests;
