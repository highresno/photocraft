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
use vectorcraft_geom::{PathData, Point};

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
    /// fork(vector-effects): the point it turns round (document px; none = the middle of the
    /// shapes), set by its handle on the image (UPSTREAM.md › Effect fixes from the 2026-12-15 rating).
    pub center: Option<[f64; 2]>,
}

impl Default for Twist {
    fn default() -> Self {
        Twist { angle: 90.0, resolution: 24.0, center: None }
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
    /// fork(vector-effects): a shape of the Vector layer the steps follow instead of a straight line (its id;
    /// 0 = straight). That shape then only guides, like Repeat's path.
    pub spine: u64,
}

impl Default for Blend {
    fn default() -> Self {
        Blend { steps: 5, spine: 0 }
    }
}

/// Where a fill pattern is big (dark) and small (light).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ramp {
    /// "none" | "linear" | "radial" | "gradient" (fork(vector-effects): darker where the paint the pattern
    /// replaces is darker, e.g. the shape's own gradient fill).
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
    if !matches!(r.ramp.as_str(), "none" | "linear" | "radial" | "gradient") {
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

/// fork(vector-effects): how dark the paint a pattern replaces is at a point (0 light or clear, 1 black): the
/// "Fill's Gradient" ramp follows it.
pub type Shade<'a> = &'a dyn Fn(Point) -> f64;

/// fork(vector-effects): fill pattern `fx` in `area`; `shade` is the replaced paint's darkness, for the
/// "Fill's Gradient" ramp.
pub fn pattern_in(fx: &Fx, area: &PathData, shade: Option<Shade>) -> PathData {
    match fx {
        Fx::Halftone(h) => halftone(area, h, shade),
        Fx::Lines(l) => line_fill(area, l, shade),
        _ => one(fx, area),
    }
}

/// fork(vector-effects): whether `fx` is a Blend along a spine shape: the spine's id.
pub fn blend_spine(fx: &Fx) -> Option<u64> {
    match fx {
        Fx::Blend(b) if b.spine != 0 => Some(b.spine),
        _ => None,
    }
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
        Fx::Halftone(h) => halftone(g, h, None),
        Fx::Lines(l) => line_fill(g, l, None),
        Fx::Scribble(s) => scribble(g, s),
        Fx::Repeat(_) | Fx::Blend(_) | Fx::Copy(_) => g.clone(),
    }
}

// fork(vector-effects): the parts of the more-effects engine, split by job (no behaviour of their own).
#[path = "hr_vector_fx_more_paths.rs"]
mod paths;
#[path = "hr_vector_fx_more_lattice.rs"]
mod lattice;
#[path = "hr_vector_fx_more_fills.rs"]
mod fills;
pub use paths::{blend_on_spine, blend_paths, path_length, trim_run};
use paths::{bounds, densified, from_cubics, map_cubic, pucker, rand2, rebuilt, repeat, repeat_path, roughen, smooth_through, trim, twist, wave};
pub use lattice::{LATTICE_PRESETS, lattice_grid, lattice_point, lattice_preset, lattice_resampled};
use lattice::lattice;
use fills::{halftone, line_fill, scribble};

#[cfg(test)]
#[path = "hr_vector_fx_more_tests.rs"]
mod tests;
