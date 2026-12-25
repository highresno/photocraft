//! fork(image-trace): Image Trace, Simplify and Smooth (UPSTREAM.md › Image Trace, Simplify and Smooth).
//!
//! - `image.trace` traces the active layer's pixels (a pixel layer, Smart Object, shape or type
//!   layer, as it looks) with Vector's tracer (`vectorcraft-trace`, copied in `crates/hr-trace`) and
//!   puts the result in a new Vector layer above it: by default one vector shape per colour, or one
//!   per traced shape. With a selection only the selected part is traced. The source layer is
//!   hidden. One History step.
//! - `vector.simplify` and `vector.smooth` refit the selected vector shapes (a selected Vector layer
//!   stands for the shapes in it) with Vector's Object › Path › Simplify and Smooth
//!   (`vectorcraft-pathops`, copied in `crates/hr-pathops`).
//!
//! The dialogs are the generated command dialogs with live canvas preview (`filter_dialog`, fork
//! lines there); `preset_fields` fills the trace dialog when its preset changes.

use photocraft_color::Color;
use photocraft_doc::{Fill, Layer, LayerContent, LayerId, LineCap, LineJoin, Path, ShapeLayer, ShapeStroke, StrokeAlign, Subpath};
use serde_json::{Map, Value, json};
use vectorcraft_geom::{Anchor, AnchorKind, PathData, Point, SubPath};
use vectorcraft_pathops as po;
use vectorcraft_trace::{Method, Mode, Palette, Raster, TraceParams};

use super::hr_pathfinder_cmds::{shape_of, targets_for, to_photo};
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, has_doc, refresh_shape};
use crate::{EngineError, Result, Session};

const TRACE: &str = "image.trace";
const SIMPLIFY: &str = "vector.simplify";
const SMOOTH: &str = "vector.smooth";

/// The preset that leaves the fields as they are.
pub const CUSTOM: &str = "Custom";

/// More anchor points than one trace makes (a photo at high fidelity can make millions).
const MAX_ANCHORS: usize = 3_000_000;

/// With Separate Shapes, more shapes than this are joined by colour instead (the Layers panel and
/// the renderer slow down with tens of thousands of layers).
const MAX_SEPARATE: usize = 3_000;

const MODES: &[(&str, Mode)] = &[("Black and White", Mode::BlackAndWhite), ("Grayscale", Mode::Grayscale), ("Color", Mode::Color), ("Flat Logo", Mode::Logo)];
const PALETTES: &[(&str, Palette)] = &[("Limited", Palette::Limited), ("Full Tone", Palette::FullTone), ("Automatic", Palette::Automatic)];
const METHODS: &[(&str, Method)] = &[("Abutting", Method::Abutting), ("Overlapping", Method::Overlapping)];

fn name_of<T: PartialEq + Copy>(table: &[(&'static str, T)], v: T) -> &'static str {
    table.iter().find(|(_, t)| *t == v).map_or("", |(n, _)| n)
}

fn pick<T: Copy>(cmd: &str, table: &[(&'static str, T)], p: &Value, key: &str) -> Result<Option<T>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            table.iter().find(|(n, _)| n.eq_ignore_ascii_case(s.trim())).map(|(_, t)| Some(*t)).ok_or_else(|| bad(cmd, format!("unknown `{key}` \"{s}\"")))
        }
        Some(_) => Err(bad(cmd, format!("`{key}` must be a string"))),
    }
}

fn num(cmd: &str, p: &Value, key: &str, lo: f64, hi: f64) -> Result<Option<f64>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|n| n.is_finite()).map(|n| Some(n.clamp(lo, hi))).ok_or_else(|| bad(cmd, format!("`{key}` must be a number"))),
    }
}

fn flag(cmd: &str, p: &Value, key: &str) -> Result<Option<bool>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_bool().map(Some).ok_or_else(|| bad(cmd, format!("`{key}` must be true or false"))),
    }
}

/// The dialog's fields for preset `name` (`None` for an unknown name or [`CUSTOM`]).
pub fn preset_fields(name: &str) -> Option<Map<String, Value>> {
    let t = vectorcraft_trace::preset(name)?;
    let mut m = Map::new();
    m.insert("mode".into(), json!(name_of(MODES, t.mode)));
    m.insert("palette".into(), json!(name_of(PALETTES, t.palette)));
    m.insert("threshold".into(), json!(t.threshold));
    m.insert("colors".into(), json!(t.colors));
    m.insert("paths".into(), json!(t.paths));
    m.insert("corners".into(), json!(t.corners));
    m.insert("noise".into(), json!(t.noise));
    m.insert("method".into(), json!(name_of(METHODS, t.method)));
    m.insert("fills".into(), json!(t.fills));
    m.insert("strokes".into(), json!(t.strokes));
    m.insert("strokeWidth".into(), json!(t.stroke_width));
    m.insert("ignoreWhite".into(), json!(t.ignore_white));
    m.insert("snapCurvesToLines".into(), json!(t.snap_curves_to_lines));
    m.insert("shapes".into(), json!(t.shapes));
    m.insert("gradients".into(), json!(t.gradients));
    Some(m)
}

/// The tracer's parameters: the preset's, with every field given on top.
fn trace_params(p: &Value) -> Result<TraceParams> {
    let c = TRACE;
    let preset = match p.get("preset") {
        None | Some(Value::Null) => "Default".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err(bad(c, "`preset` must be a string")),
    };
    let mut t = if preset.eq_ignore_ascii_case(CUSTOM) {
        TraceParams::default()
    } else {
        vectorcraft_trace::preset(&preset).ok_or_else(|| bad(c, format!("unknown `preset` \"{preset}\"")))?
    };
    if let Some(v) = pick(c, MODES, p, "mode")? {
        t.mode = v;
    }
    if let Some(v) = pick(c, PALETTES, p, "palette")? {
        t.palette = v;
    }
    if let Some(v) = pick(c, METHODS, p, "method")? {
        t.method = v;
    }
    if let Some(v) = num(c, p, "threshold", 0.0, 255.0)? {
        t.threshold = v.round() as u8;
    }
    if let Some(v) = num(c, p, "colors", 1.0, 256.0)? {
        t.colors = v.round() as u32;
    }
    if let Some(v) = num(c, p, "paths", 0.0, 100.0)? {
        t.paths = v;
    }
    if let Some(v) = num(c, p, "corners", 0.0, 100.0)? {
        t.corners = v;
    }
    if let Some(v) = num(c, p, "noise", 1.0, 1000.0)? {
        t.noise = v.round() as u32;
    }
    if let Some(v) = num(c, p, "strokeWidth", 0.1, 1000.0)? {
        t.stroke_width = v;
    }
    if let Some(v) = flag(c, p, "fills")? {
        t.fills = v;
    }
    if let Some(v) = flag(c, p, "strokes")? {
        t.strokes = v;
    }
    if let Some(v) = flag(c, p, "ignoreWhite")? {
        t.ignore_white = v;
    }
    if let Some(v) = flag(c, p, "snapCurvesToLines")? {
        t.snap_curves_to_lines = v;
    }
    if let Some(v) = flag(c, p, "shapes")? {
        t.shapes = v;
    }
    if let Some(v) = flag(c, p, "gradients")? {
        t.gradients = v;
    }
    if !t.fills && !t.strokes {
        t.fills = true;
    }
    // Groups come from the Vector layer.
    t.auto_grouping = false;
    Ok(t)
}

fn sub_from(sp: &SubPath, op: photocraft_doc::PathOp, dx: f64, dy: f64) -> Subpath {
    let p = |q: Point| photocraft_geom::Point { x: q.x + dx, y: q.y + dy };
    let knots = sp
        .anchors
        .iter()
        .map(|a| photocraft_doc::Knot { anchor: p(a.p), in_ctrl: p(a.h_in), out_ctrl: p(a.h_out), smooth: a.kind == AnchorKind::Smooth })
        .collect();
    Subpath { closed: sp.closed, knots, op }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn color(c: [u8; 3]) -> Color {
    Color::rgb(f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0)
}

/// One traced look: a fill colour (or the gradient of traced path `gradient`), or a stroke of a
/// colour, width and cap.
#[derive(PartialEq)]
struct Look {
    color: [u8; 3],
    stroke: Option<(u64, bool)>,
    gradient: Option<usize>,
}

/// fork(image-trace): a traced linear gradient as a shape fill, laid out over the canvas (`align` off) so its
/// start and end land where the tracer found them.
fn gradient_fill(g: &vectorcraft_trace::TracedGradient, dx: f64, dy: f64, canvas: photocraft_geom::Rect) -> Fill {
    let from = [(g.start.x + dx) as f32, (g.start.y + dy) as f32];
    let to = [(g.end.x + dx) as f32, (g.end.y + dy) as f32];
    let style = photocraft_doc::GradientStyle::Linear;
    let (angle, scale, offset) = photocraft_compose::gradient_fill::from_handles(style, from, to, canvas, 0.0);
    let mut stops: Vec<(f32, Color)> = g.stops.iter().map(|(t, c)| ((*t as f32).clamp(0.0, 1.0), color(*c))).collect();
    if stops.is_empty() {
        stops.push((0.0, Color::BLACK));
    }
    Fill::Gradient {
        stops,
        angle: if angle.is_finite() { angle } else { 0.0 },
        scale: if scale.is_finite() { scale.clamp(0.001, 1000.0) } else { 1.0 },
        style,
        reverse: false,
        opacity_stops: Vec::new(),
        midpoints: Vec::new(),
        offset: if offset.0.is_finite() && offset.1.is_finite() { offset } else { (0.0, 0.0) },
        dither: true,
        align: false,
    }
}

fn shape_for(look: &Look, path: Path, gradient: Option<Fill>) -> ShapeLayer {
    let paint = gradient.filter(|_| look.stroke.is_none()).unwrap_or_else(|| Fill::Solid(color(look.color)));
    match look.stroke {
        None => ShapeLayer { path, fill: Some(paint), ..ShapeLayer::default() },
        Some((w, square)) => ShapeLayer {
            path,
            fill: None,
            stroke: Some(ShapeStroke {
                width: (f64::from_bits(w) as f32).max(0.1),
                paint,
                align: StrokeAlign::Center,
                cap: if square { LineCap::Square } else { LineCap::Round },
                join: LineJoin::Round,
                ..ShapeStroke::default()
            }),
            ..ShapeLayer::default()
        },
    }
}

/// The options of a trace that are not the tracer's own.
#[derive(Clone, Copy)]
struct Opts {
    separate: bool,
    optimal: bool,
    snap_arcs: bool,
    ai_cleanup: bool,
}

/// fork(image-trace): what a trace made on its worker, put into the document as one History step.
struct Traced {
    made: Vec<(String, ShapeLayer)>,
    anchors: usize,
    traced_anchors: usize,
    colors: usize,
    joined_by_color: bool,
    cleanup: &'static str,
}

/// Where the trace's stages end on the progress bar: reading the layer, AI Clean-Up, tracing (the
/// curve fitting and shapes take the rest).
const READ_DONE: f32 = 0.05;
const CLEAN_DONE: f32 = 0.35;
const TRACE_DONE: f32 = 0.9;

/// fork(image-trace): whether `l` can be traced (the panel's Trace button and the menu item are
/// off otherwise): a layer with pixels of its own that has any.
pub fn traceable(l: &Layer) -> std::result::Result<(), String> {
    let surf = l.source_surface().ok_or("Image Trace needs a layer with pixels: select a pixel layer, Smart Object, shape or type layer")?;
    if surf.tile_bounds().is_empty() {
        return Err("the layer is empty".into());
    }
    Ok(())
}

/// fork(image-trace): `image.trace` runs as a background job (progress and Cancel in the status
/// bar, like the other heavy commands): the work reads a copy of the document on a worker and the
/// result lands as one History step. Inline (tests, CLI, the dialog's preview) it runs at once.
fn image_trace(s: &mut Session, p: &Value) -> Result<Value> {
    let params = trace_params(p)?;
    let opts = Opts {
        separate: flag(TRACE, p, "separateShapes")?.unwrap_or(false),
        optimal: flag(TRACE, p, "optimalCurves")?.unwrap_or(true),
        snap_arcs: flag(TRACE, p, "snapArcs")?.unwrap_or(true),
        ai_cleanup: flag(TRACE, p, "aiCleanup")?.unwrap_or(false),
    };
    let hide = flag(TRACE, p, "hideSource")?.unwrap_or(true);
    let d = s.active().ok_or(EngineError::NoDocument)?;
    let source = d.active_layer.ok_or_else(|| bad(TRACE, "select the layer to trace"))?;
    traceable(d.doc.layer(source).ok_or(EngineError::NoLayer(source))?).map_err(|e| bad(TRACE, e))?;
    let base = d.doc.clone();
    crate::jobs::run(s, "Image Trace", true, move |ctx| trace_layer(&base, source, &params, opts, ctx), move |s, t| put_trace(s, source, hide, t))
}

/// fork(image-trace): traces layer `source` of `base` as it shows on the canvas: with its live
/// effects, live filters, masks and fill opacity (Q13 of the 2026-12-12 review: "trace what you
/// see"), at full opacity. Checks `ctx` between stages and inside the tracer and AI Clean-Up.
fn trace_layer(base: &photocraft_doc::Document, source: LayerId, params: &TraceParams, o: Opts, ctx: &crate::jobs::JobCtx) -> Result<Traced> {
    ctx.progress(0.0, "Reading the layer");
    let mut doc = base.clone();
    let layer = doc.layer(source).cloned().ok_or(EngineError::NoLayer(source))?;
    let canvas = doc.bounds();
    let reach = photocraft_compose::layer_bounds(&layer, canvas).inflate(photocraft_compose::effects::margin(&layer).max(0)).intersect(&canvas);
    let shown = crate::rasterize_style_cmds::render_alone(&mut doc, &layer, reach);
    let area = shown.content_bounds().intersect(&canvas);
    if area.is_empty() {
        return Err(bad(TRACE, "the layer is empty"));
    }
    let (w, h) = (area.width(), area.height());
    let mut px = photocraft_algo::selection::rgba8_image(&shown, area);
    drop(shown);
    // With a selection, only what it selects (its partial pixels partly).
    if let Some(sel) = doc.selection.as_ref() {
        let mask = photocraft_algo::selection::mask_from_surface(Some(sel), area);
        for (q, m) in px.iter_mut().zip(mask) {
            q[3] = (f32::from(q[3]) * m.clamp(0.0, 1.0)).round() as u8;
        }
    }
    let raster = Raster { width: w, height: h, rgba: px.into_iter().flatten().collect() };
    ctx.check()?;
    // fork(image-trace): AI clean-up traces an upscaled, de-noised copy (Real-ESRGAN), then scales back.
    let (cleanup, cleaned) = if o.ai_cleanup {
        ctx.progress(READ_DONE, "Cleaning up with AI");
        ai_upscaled(&raster, &|f| {
            ctx.progress(READ_DONE + (CLEAN_DONE - READ_DONE) * f, "");
            !ctx.cancelled()
        })
    } else {
        ("off", None)
    };
    ctx.check()?;
    let mut tparams = params.clone();
    let factor = cleaned.as_ref().map_or(1.0, |(f, _)| *f);
    if factor > 1.0 {
        tparams.noise = ((f64::from(params.noise) * factor * factor).round() as u32).max(1);
        tparams.stroke_width = params.stroke_width * factor;
    }
    let traced_from = cleaned.as_ref().map_or(&raster, |(_, r)| &**r);
    ctx.progress(CLEAN_DONE, "Tracing");
    let steps = |done: u64, total: u64| {
        if total > 0 {
            ctx.progress(CLEAN_DONE + (TRACE_DONE - CLEAN_DONE) * (done.min(total) as f32 / total as f32), "");
        }
        !ctx.cancelled()
    };
    let mut result = match vectorcraft_trace::trace_watched(traced_from, &tparams, MAX_ANCHORS, &steps) {
        Ok(r) => r,
        Err(vectorcraft_trace::TraceError::Cancelled) => return Err(EngineError::Cancelled),
        Err(e) => return Err(bad(TRACE, e.to_string())),
    };
    drop(cleaned);
    if factor > 1.0 {
        scale_result(&mut result, 1.0 / factor);
    }
    let traced_anchors = result.anchor_count();
    ctx.progress(TRACE_DONE, "Fitting curves");
    if o.optimal || o.snap_arcs {
        refit_traced(&mut result, params, o.optimal, o.snap_arcs);
    }
    ctx.check()?;
    if result.paths.is_empty() {
        return Err(bad(TRACE, "nothing to trace with these settings"));
    }
    let separate = o.separate;
    let (dx, dy) = (f64::from(area.x0), f64::from(area.y0));
    let photo = |pd: &PathData| -> Path {
        let mut path = to_photo(pd);
        for sp in &mut path.subpaths {
            for k in &mut sp.knots {
                for q in [&mut k.anchor, &mut k.in_ctrl, &mut k.out_ctrl] {
                    q.x += dx;
                    q.y += dy;
                }
            }
        }
        path
    };
    let look = |i: usize, t: &vectorcraft_trace::TracedPath| Look {
        color: t.color,
        stroke: t.stroke.map(|w| (w.to_bits(), t.square_caps)),
        gradient: t.gradient.as_ref().map(|_| i),
    };
    let paint = |t: &vectorcraft_trace::TracedPath| t.gradient.as_ref().map(|g| gradient_fill(g, dx, dy, canvas));
    // Bottom-most first, as the tracer gives them.
    let mut made: Vec<(String, ShapeLayer)> = Vec::new();
    let joined = !separate || result.paths.len() > MAX_SEPARATE;
    if joined {
        // Abutting: one shape per look, in the order each look first appears; a look's paths never
        // overlap each other (each colour's own areas), so they make one even-odd path.
        // fork(image-trace): Overlapping stacks paths that are filled whole, so only a run of one
        // look in a row joins, each path its own part (a union): joining further would drop a
        // later path under the colours between, and nested paths of one colour would cut holes.
        // Flat Logo stacks its shapes the same way.
        let stacked = params.method == Method::Overlapping || params.mode == Mode::Logo;
        let mut groups: Vec<(Look, Vec<Subpath>, Option<Fill>)> = Vec::new();
        for (ti, t) in result.paths.iter().enumerate() {
            let l = look(ti, t);
            let found = if stacked { groups.last().filter(|(g, _, _)| *g == l).map(|_| groups.len() - 1) } else { groups.iter().position(|(g, _, _)| *g == l) };
            let i = match found {
                Some(i) => i,
                None => {
                    groups.push((l, Vec::new(), paint(t)));
                    groups.len() - 1
                }
            };
            let mut subs: Vec<Subpath> =
                t.path.subpaths.iter().filter(|sp| sp.anchors.len() >= 2).map(|sp| sub_from(sp, photocraft_doc::PathOp::Join, dx, dy)).collect();
            if stacked && let Some(first) = subs.first_mut() {
                first.op = photocraft_doc::PathOp::Combine;
            }
            if let Some((_, v, _)) = groups.get_mut(i) {
                v.extend(subs);
            }
        }
        for (l, mut subs, fill) in groups {
            if let Some(first) = subs.first_mut() {
                first.op = photocraft_doc::PathOp::Combine;
            } else {
                continue;
            }
            let path = Path { subpaths: subs, fill_rule: photocraft_doc::FillRule::EvenOdd, inverted: false };
            made.push((hex(l.color), shape_for(&l, path, fill)));
        }
    } else {
        for (ti, t) in result.paths.iter().enumerate() {
            let path = photo(&t.path);
            if path.subpaths.is_empty() {
                continue;
            }
            made.push((hex(t.color), shape_for(&look(ti, t), path, paint(t))));
        }
    }
    for (_, sh) in &made {
        photocraft_vector::flatten::validate_shape(&sh.path, sh.stroke.as_ref()).map_err(|e| bad(TRACE, e))?;
    }
    Ok(Traced {
        made,
        anchors: result.anchor_count(),
        traced_anchors,
        colors: result.palette.len(),
        joined_by_color: joined && separate,
        cleanup,
    })
}

/// fork(image-trace): puts a finished trace into the document: a new Vector layer above
/// `source`, which is hidden when `hide`. One History step.
fn put_trace(s: &mut Session, source: LayerId, hide: bool, t: Traced) -> Result<Value> {
    let count = t.made.len();
    let made = t.made;
    let vector = s.edit("Image Trace", |doc, active| {
        if doc.layer(source).is_none() {
            return Err(EngineError::NoLayer(source));
        }
        let snapshot = doc.clone();
        let name = doc.next_layer_name("Image Trace");
        let mut group = crate::hr_vector_layer::new_layer(name);
        if let Some(children) = group.children_mut() {
            for (n, mut sh) in made {
                refresh_shape(&snapshot, &mut sh);
                children.push(Layer::new(n, LayerContent::Shape(sh)));
            }
        }
        let id = doc.insert_above(Some(source), group);
        if hide && let Some(l) = doc.layer_mut(source) {
            l.visible = false;
        }
        *active = Some(id);
        Ok(id)
    })?;
    crate::layer_multi_cmds::reselect(s, vec![vector], Some(vector));
    Ok(json!({"layer": vector.0, "shapes": count, "anchors": t.anchors, "tracedAnchors": t.traced_anchors, "colors": t.colors, "joinedByColor": t.joined_by_color, "aiCleanup": t.cleanup}))
}

/// The last AI clean-up: the source's hash, the factor and the upscaled raster (the live preview
/// traces the same pixels again on every change).
static CLEANED: std::sync::Mutex<Option<(u64, f64, std::sync::Arc<Raster>)>> = std::sync::Mutex::new(None);

/// Upscaled source pixels at most this many on the longer side.
const CLEAN_MAX_SIDE: u32 = 4096;

/// fork(image-trace): `raster` upscaled and cleaned by Real-ESRGAN, as `(status, Some((factor, raster)))`; the
/// factor is 4, 2 or 1 (four times, box-averaged down to fit [`CLEAN_MAX_SIDE`]). Without the
/// model (downloading, AI off, too large) the status says why and nothing is cleaned.
/// `tick` gets the share done (`0..=1`) and answers whether to go on.
fn ai_upscaled(raster: &Raster, tick: &dyn Fn(f32) -> bool) -> (&'static str, Option<(f64, std::sync::Arc<Raster>)>) {
    use std::hash::{Hash, Hasher};
    if !photocraft_ml::upscale_ready() {
        return ("not ready", None);
    }
    let (w, h) = (raster.width as usize, raster.height as usize);
    let side = raster.width.max(raster.height).max(1);
    let factor: usize = if side.saturating_mul(4) <= CLEAN_MAX_SIDE {
        4
    } else if side.saturating_mul(2) <= CLEAN_MAX_SIDE {
        2
    } else {
        1
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (w, h, factor).hash(&mut hasher);
    raster.rgba.hash(&mut hasher);
    let key = hasher.finish();
    let mut memo = CLEANED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((k, f, r)) = memo.as_ref()
        && *k == key
    {
        // fork(image-trace): shared, not copied (up to 4096 × 4096 px on every preview change).
        return ("on", Some((*f, std::sync::Arc::clone(r))));
    }
    // Straight RGB over white where transparent (the model has no alpha).
    let rgb: Vec<[f32; 3]> = raster
        .rgba
        .chunks_exact(4)
        .map(|q| {
            let a = f32::from(q[3]) / 255.0;
            [0, 1, 2].map(|c| f32::from(q[c]) / 255.0 * a + (1.0 - a))
        })
        .collect();
    let Ok((uw, uh, up)) = photocraft_ml::upscale(photocraft_ml::Image { w, h, px: &rgb }, tick) else {
        return ("failed", None);
    };
    if uw != w * 4 || uh != h * 4 {
        return ("failed", None);
    }
    // Down to the factor by averaging blocks; alpha comes from the source, nearest pixel.
    let k = 4 / factor;
    let (ow, oh) = (w * factor, h * factor);
    let mut rgba = Vec::with_capacity(ow * oh * 4);
    for y in 0..oh {
        for x in 0..ow {
            let mut acc = [0.0f32; 3];
            for yy in 0..k {
                for xx in 0..k {
                    let q = up.get((y * k + yy) * uw + x * k + xx).copied().unwrap_or([1.0; 3]);
                    for c in 0..3 {
                        acc[c] += q[c];
                    }
                }
            }
            let n = (k * k) as f32;
            let a = raster.rgba.get(((y / factor) * w + x / factor) * 4 + 3).copied().unwrap_or(0);
            rgba.extend(acc.map(|v| (v / n * 255.0).round().clamp(0.0, 255.0) as u8));
            rgba.push(a);
        }
    }
    let out = std::sync::Arc::new(Raster { width: ow as u32, height: oh as u32, rgba });
    *memo = Some((key, factor as f64, std::sync::Arc::clone(&out)));
    ("on", Some((factor as f64, out)))
}

/// fork(image-trace): scales a trace's geometry by `k` (back from an upscaled trace).
fn scale_result(result: &mut vectorcraft_trace::TraceResult, k: f64) {
    let sc = |p: &mut Point| {
        p.x *= k;
        p.y *= k;
    };
    for t in &mut result.paths {
        for sp in &mut t.path.subpaths {
            for a in sp.anchors.iter_mut() {
                sc(&mut a.p);
                sc(&mut a.h_in);
                sc(&mut a.h_out);
            }
        }
        if let Some(w) = t.stroke.as_mut() {
            *w *= k;
        }
        if let Some(g) = t.gradient.as_mut() {
            sc(&mut g.start);
            sc(&mut g.end);
        }
        // The exact shape's numbers are in the upscaled frame: the outline (scaled) stays.
        t.shape = None;
    }
}

/// fork(image-trace): the tolerance (px) the optimal refit of a trace may stray, from its Paths fidelity:
/// tight at 100 %, looser at 0 %.
fn trace_tolerance(params: &TraceParams) -> f64 {
    0.3 + (100.0 - params.paths.clamp(0.0, 100.0)) / 100.0 * 1.2
}

/// fork(image-trace): refits every traced path with optimal curves and snaps pieces to exact lines and arcs
/// (`photocraft-hr-fit`), keeping the edges abutting shapes share identical. Exact shapes (the
/// Shapes option) stay as they are.
fn refit_traced(result: &mut vectorcraft_trace::TraceResult, params: &TraceParams, optimal: bool, snap_arcs: bool) {
    let fit = photocraft_hr_fit::Fit {
        tolerance: trace_tolerance(params),
        // Higher Corners: more corners kept.
        corner_angle_deg: 60.0 - params.corners.clamp(0.0, 100.0) * 0.45,
        snap_lines: true,
        snap_arcs,
        refit: optimal,
    };
    let mut all: Vec<SubPath> = Vec::new();
    let mut owner: Vec<usize> = Vec::new();
    for (i, t) in result.paths.iter().enumerate() {
        if t.shape.is_some() {
            continue;
        }
        for sp in &t.path.subpaths {
            all.push(sp.clone());
            owner.push(i);
        }
    }
    if all.is_empty() {
        return;
    }
    let fitted = photocraft_hr_fit::refit_shared(&all, &fit);
    let mut by_path: Vec<Vec<SubPath>> = vec![Vec::new(); result.paths.len()];
    for (sp, &i) in fitted.into_iter().zip(&owner) {
        if let Some(v) = by_path.get_mut(i) {
            v.push(sp);
        }
    }
    for (t, subs) in result.paths.iter_mut().zip(by_path) {
        if t.shape.is_none() && !subs.is_empty() {
            t.path = PathData::new(subs);
        }
    }
}

// ---------- Simplify and Smooth ----------

fn to_vector(sp: &Subpath) -> SubPath {
    let pt = |q: photocraft_geom::Point| Point::new(q.x, q.y);
    let anchors = sp
        .knots
        .iter()
        .map(|k| Anchor { p: pt(k.anchor), h_in: pt(k.in_ctrl), h_out: pt(k.out_ctrl), kind: if k.smooth { AnchorKind::Smooth } else { AnchorKind::Corner } })
        .collect();
    SubPath::new(anchors, sp.closed)
}

/// `path` with each subpath of two or more anchors refitted by `f`, keeping its operation.
fn refit(path: &Path, f: &dyn Fn(&PathData) -> PathData) -> Path {
    let mut out = path.clone();
    out.subpaths = path
        .subpaths
        .iter()
        .filter_map(|sp| {
            if sp.knots.len() < 2 {
                return Some(sp.clone());
            }
            let fitted = f(&PathData::new(vec![to_vector(sp)]));
            fitted.subpaths.first().filter(|v| v.anchors.len() >= 2).map(|v| sub_from(v, sp.op, 0.0, 0.0))
        })
        .collect();
    out
}

fn anchors_of(path: &Path) -> usize {
    path.subpaths.iter().map(|sp| sp.knots.len()).sum()
}

/// The selected shapes' bounds' longer side, in px.
fn selection_size(s: &Session, ids: &[LayerId]) -> f64 {
    let Some(d) = s.active() else { return 0.0 };
    let mut b: Option<(f64, f64, f64, f64)> = None;
    for id in ids {
        let Ok((_, sh)) = shape_of(&d.doc, *id) else { continue };
        for k in sh.path.subpaths.iter().flat_map(|sp| sp.knots.iter()) {
            let (x, y) = (k.anchor.x, k.anchor.y);
            b = Some(match b {
                None => (x, y, x, y),
                Some((a, c, e, g)) => (a.min(x), c.min(y), e.max(x), g.max(y)),
            });
        }
    }
    b.map_or(0.0, |(x0, y0, x1, y1)| (x1 - x0).max(y1 - y0))
}

/// Auto-Simplify's level for the selected vector shapes (the Simplify dialog opens at it).
pub fn auto_simplify_level(s: &Session) -> f64 {
    let ids = targets_for(s, SIMPLIFY).unwrap_or_default();
    po::auto_simplify_level(selection_size(s, &ids))
}

fn edit_shapes(s: &mut Session, cmd: &str, label: &str, f: &dyn Fn(&Path) -> Path) -> Result<Value> {
    let ids = targets_for(s, cmd)?;
    if ids.is_empty() {
        return Err(bad(cmd, "select vector shapes, or a Vector layer holding them"));
    }
    let doc = &s.active().ok_or(EngineError::NoDocument)?.doc;
    let mut changes = Vec::with_capacity(ids.len());
    let (mut before, mut after) = (0usize, 0usize);
    for id in &ids {
        let (_, sh) = shape_of(doc, *id)?;
        let path = f(&sh.path);
        before += anchors_of(&sh.path);
        after += anchors_of(&path);
        photocraft_vector::flatten::validate_shape(&path, sh.stroke.as_ref()).map_err(|e| bad(cmd, e))?;
        changes.push((*id, path));
    }
    s.edit(label, |doc, _| {
        let snapshot = doc.clone();
        for (id, path) in changes {
            if let Some(Layer { content: LayerContent::Shape(sh), .. }) = doc.layer_mut(id) {
                sh.path = path;
                sh.live = None;
                sh.psd_raw = None;
                refresh_shape(&snapshot, sh);
            }
        }
        Ok(())
    })?;
    Ok(json!({"layers": ids.iter().map(|i| i.0).collect::<Vec<_>>(), "before": before, "after": after}))
}

fn simplify(s: &mut Session, p: &Value) -> Result<Value> {
    let auto = flag(SIMPLIFY, p, "auto")?.unwrap_or(false);
    let level = match num(SIMPLIFY, p, "level", 0.0, 100.0)? {
        Some(l) if !auto => l.round(),
        _ => auto_simplify_level(s),
    };
    let corner = num(SIMPLIFY, p, "cornerAngle", 0.0, 180.0)?.unwrap_or(30.0);
    let straight = flag(SIMPLIFY, p, "straightLines")?.unwrap_or(false);
    let method = match p.get("method") {
        None | Some(Value::Null) => "best".to_string(),
        Some(Value::String(m)) if ["best", "optimal", "classic"].contains(&m.trim().to_ascii_lowercase().as_str()) => m.trim().to_ascii_lowercase(),
        Some(_) => return Err(bad(SIMPLIFY, "`method` must be \"Best\", \"Optimal\" or \"Classic\"")),
    };
    let snap = flag(SIMPLIFY, p, "snap")?.unwrap_or(true);
    let tolerance = po::simplify_level_tolerance(level).clamp(1e-4, 1e4);
    let opts = po::SimplifyOptions { tolerance, corner_angle_deg: corner, straight_lines: straight, ..Default::default() };
    let fit = photocraft_hr_fit::Fit { tolerance, corner_angle_deg: corner, snap_lines: snap, snap_arcs: snap, refit: true };
    // fork(image-trace): Best keeps whichever of the classic and the optimal fit has fewer anchors (both stay
    // within the tolerance); Convert to Straight Lines is classic only.
    let pick = |pd: &PathData| -> PathData {
        let classic = || po::simplify_with(pd, &opts);
        let optimal = || PathData::new(pd.subpaths.iter().map(|sp| photocraft_hr_fit::fit_subpath(sp, &fit)).collect());
        match method.as_str() {
            _ if straight => classic(),
            "classic" => classic(),
            "optimal" => optimal(),
            _ => {
                let (a, b) = (classic(), optimal());
                if b.anchor_count() < a.anchor_count() { b } else { a }
            }
        }
    };
    let mut out = edit_shapes(s, SIMPLIFY, "Simplify", &|path| refit(path, &pick))?;
    out["level"] = json!(level);
    Ok(out)
}

fn smooth(s: &mut Session, p: &Value) -> Result<Value> {
    let level = num(SMOOTH, p, "level", 0.0, 100.0)?.unwrap_or(po::SMOOTH_AUTO_LEVEL).round();
    // fork(image-trace): the smoothed path is refitted with optimal curves (fewer anchors, no visible change).
    let fit = photocraft_hr_fit::Fit { tolerance: 0.25, corner_angle_deg: 30.0, snap_lines: false, snap_arcs: false, refit: true };
    let smoothed = |pd: &PathData| {
        let sm = po::smooth_level(pd, level);
        PathData::new(sm.subpaths.iter().map(|sp| photocraft_hr_fit::fit_subpath(sp, &fit)).collect())
    };
    let mut out = edit_shapes(s, SMOOTH, "Smooth", &|path| refit(path, &smoothed))?;
    out["level"] = json!(level);
    Ok(out)
}

fn has_layer(s: &Session) -> std::result::Result<(), String> {
    let d = s.active().ok_or("no document open")?;
    let l = d.active_layer.and_then(|id| d.doc.layer(id)).ok_or("select the layer to trace")?;
    traceable(l) // fork(image-trace): the same check the trace makes
}

/// The trace dialog's preset list, in panel order, then Custom.
pub const TRACE_PARAMS: &str = concat!(
    r#"{"preset":"Default|Auto Color|High Fidelity Photo|Low Fidelity Photo|3 Colors|6 Colors|16 Colors|Shades of Gray|Black and White Logo|Sketched Art|Silhouettes|Line Art|Technical Drawing|Outline|Flat Logo|Custom"="Default","#,
    r#""mode":"Black and White|Grayscale|Color|Flat Logo"="Black and White","palette":"Limited|Full Tone|Automatic"="Limited","#,
    r#""threshold":0..255=128,"colors":1..256=6,"paths":0..100=50,"corners":0..100=75,"noise":1..100=25,"#,
    r#""method":"Abutting|Overlapping"="Abutting","fills":bool=true,"strokes":bool=false,"strokeWidth":1..100=10,"#,
    r#""ignoreWhite":bool=false,"snapCurvesToLines":bool=false,"shapes":bool=false,"gradients":bool=false,"optimalCurves":bool=true,"snapArcs":bool=true,"aiCleanup":bool=false,"#,
    r#""separateShapes":bool=false,"hideSource":bool=true}"#
);

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: TRACE, label: "Image Trace…", menu: &[], shortcut: None, params: TRACE_PARAMS, enabled: has_layer, run: image_trace, journal: true
        },
        CommandSpec {
            id: SIMPLIFY,
            label: "Simplify…",
            menu: &[],
            shortcut: None,
            params: r#"{"level":0..100=50,"cornerAngle":0..180=30,"straightLines":bool=false,"method":"Best|Optimal|Classic"="Best","snap":bool=true} (or "auto":true; the selected vector shapes, or the shapes in a selected Vector layer) → {layers,before,after,level}"#,
            enabled: has_doc,
            run: simplify,
            journal: true,
        },
        CommandSpec {
            id: SMOOTH,
            label: "Smooth…",
            menu: &[],
            shortcut: None,
            params: r#"{"level":0..100=50} (the selected vector shapes, or the shapes in a selected Vector layer) → {layers,before,after,level}"#,
            enabled: has_doc,
            run: smooth,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    /// A layer with a black and a red square over a white background.
    fn art() -> Session {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 160, "height": 120, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("select.rect", json!({"x": 10, "y": 10, "width": 60, "height": 60})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#000000"})).unwrap();
        s.execute("select.rect", json!({"x": 90, "y": 20, "width": 50, "height": 50})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#FF0000"})).unwrap();
        s.execute("select.deselect", json!({})).unwrap();
        s
    }

    #[test]
    fn trace_makes_a_vector_layer_and_undo_removes_it() {
        let mut s = art();
        let before = s.active().unwrap().doc.walk().len();
        let r = s.execute("image.trace", json!({"preset": "6 Colors"})).unwrap();
        assert!(r["shapes"].as_u64().unwrap() >= 2, "{r}");
        assert!(s.active().unwrap().doc.walk().len() > before);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.active().unwrap().doc.walk().len(), before);
    }

    #[test]
    fn simplify_never_adds_anchors() {
        let mut s = art();
        s.execute("image.trace", json!({"preset": "6 Colors", "paths": 100})).unwrap();
        let r = s.execute("vector.simplify", json!({"level": 20})).unwrap();
        assert!(r["after"].as_u64() <= r["before"].as_u64(), "{r}");
    }

    #[test]
    fn optimal_curves_never_add_anchors_and_snap_a_disc_to_arcs() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("select.rect", json!({"x": 30, "y": 30, "width": 140, "height": 140, "ellipse": true})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#000000"})).unwrap();
        s.execute("select.deselect", json!({})).unwrap();
        let r = s.execute("image.trace", json!({"preset": "Black and White Logo", "optimalCurves": true})).unwrap();
        // A disc's trace has level and upright flats with 1 px steps beside them: refitted it is a
        // handful of smooth curves.
        assert!(r["anchors"].as_u64().unwrap() * 2 < r["tracedAnchors"].as_u64().unwrap(), "{r}");
        s.execute("edit.undo", json!({})).unwrap();
        let plain = s.execute("image.trace", json!({"preset": "Black and White Logo", "optimalCurves": false, "snapArcs": false})).unwrap();
        assert_eq!(plain["anchors"], plain["tracedAnchors"], "{plain}");
    }

    #[test]
    fn gradients_become_gradient_fills() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 240, "height": 120, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("paint.gradient", json!({"from": [0, 60], "to": [240, 60], "colors": ["#0000FF", "#FFFF00"]})).unwrap();
        s.execute("image.trace", json!({"preset": "Custom", "mode": "Color", "colors": 6, "gradients": true})).unwrap();
        let d = s.active().unwrap();
        let any = d.doc.walk().iter().any(|(_, _, l)| matches!(&l.content, photocraft_doc::LayerContent::Shape(sh) if matches!(sh.fill, Some(photocraft_doc::Fill::Gradient { .. }))));
        assert!(any, "no traced gradient fill");
    }

    /// Flat Logo joined both red discs into one shape: the white ring between them went under the
    /// big one and the small one became a hole.
    #[test]
    fn flat_logo_keeps_a_ring_between_two_discs_of_one_colour() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 200, "height": 200, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        for (r, c) in [(80, "#d03020"), (55, "#ffffff"), (30, "#d03020")] {
            s.execute("select.rect", json!({"x": 100 - r, "y": 100 - r, "width": 2 * r, "height": 2 * r, "ellipse": true})).unwrap();
            s.execute("edit.fill", json!({"contents": "color", "color": c})).unwrap();
        }
        s.execute("select.deselect", json!({})).unwrap();
        s.execute("image.trace", json!({"preset": "Flat Logo"})).unwrap();
        let buf = photocraft_compose::flatten(&s.active().unwrap().doc);
        let at = |x: i32| buf.px[(100 * 200 + x) as usize];
        let (inner, ring, outer) = (at(100), at(142), at(168));
        assert!(inner[0] > 0.7 && inner[1] < 0.3, "the small disc: {inner:?}");
        assert!(ring[1] > 0.95 && ring[3] > 0.99, "the ring: {ring:?}");
        assert!(outer[0] > 0.7 && outer[1] < 0.3, "the big disc: {outer:?}");
    }

    #[test]
    fn ai_cleanup_without_the_model_still_traces() {
        let mut s = art();
        let r = s.execute("image.trace", json!({"preset": "6 Colors", "aiCleanup": true})).unwrap();
        assert_eq!(r["aiCleanup"], "not ready");
    }

    #[test]
    fn simplify_methods_and_bad_method() {
        let mut s = art();
        s.execute("image.trace", json!({"preset": "6 Colors", "paths": 100})).unwrap();
        for m in ["Best", "Optimal", "Classic"] {
            let r = s.execute("vector.simplify", json!({"level": 30, "method": m})).unwrap();
            assert!(r["after"].as_u64() <= r["before"].as_u64(), "{m}: {r}");
        }
        assert!(s.execute("vector.simplify", json!({"method": "magic"})).is_err());
        assert!(s.execute("vector.smooth", json!({"level": 40})).is_ok());
    }

    /// fork(image-trace): Trace runs as a background job (progress, Cancel) and lands as one step.
    #[test]
    fn trace_runs_as_a_background_job() {
        let mut s = art();
        let before = s.active().unwrap().doc.walk().len();
        let id = match s.start("image.trace", json!({"preset": "6 Colors"})).unwrap() {
            crate::jobs::Started::Job(id) => id,
            crate::jobs::Started::Done(v) => panic!("ran inline: {v}"),
        };
        let r = s.wait_job(id).unwrap();
        assert!(r["shapes"].as_u64().unwrap() >= 2, "{r}");
        assert!(s.active().unwrap().doc.walk().len() > before);
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.active().unwrap().doc.walk().len(), before);
    }

    /// fork(image-trace): what the layer shows is traced, live effects included (a red stroke
    /// effect around a black square gives a red shape).
    #[test]
    fn trace_includes_live_effects() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 160, "height": 160, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        s.execute("select.rect", json!({"x": 40, "y": 40, "width": 80, "height": 80})).unwrap();
        s.execute("edit.fill", json!({"contents": "color", "color": "#000000"})).unwrap();
        s.execute("select.deselect", json!({})).unwrap();
        s.execute("layer.layerStyle.stroke", json!({"size": 8, "position": "outside", "color": "#ff0000"})).unwrap();
        s.execute("image.trace", json!({"preset": "Custom", "mode": "Color", "palette": "Limited", "colors": 3})).unwrap();
        let d = s.active().unwrap();
        let reddish = d.doc.walk().iter().any(|(_, _, l)| {
            matches!(&l.content, photocraft_doc::LayerContent::Shape(sh)
                if matches!(sh.fill, Some(photocraft_doc::Fill::Solid(c)) if c.c[0] > 0.6 && c.c[1] < 0.4 && c.c[2] < 0.4))
        });
        assert!(reddish, "the stroke effect was not traced");
    }

    /// fork(image-trace): an empty layer can't be traced, so the command (and the panel's Trace
    /// button) is off.
    #[test]
    fn trace_is_off_on_an_empty_layer() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 64, "height": 64, "background": "white"})).unwrap();
        s.execute("layer.new.layer", json!({})).unwrap();
        assert!(!s.is_enabled("image.trace"));
        assert!(s.execute("image.trace", json!({})).is_err());
    }

    #[test]
    fn bad_params_are_errors() {
        let mut s = art();
        for p in [json!({"preset": "nope"}), json!({"mode": 3}), json!({"colors": "x"}), json!({"fills": 1})] {
            assert!(s.execute("image.trace", p).is_err());
        }
        assert!(s.execute("vector.simplify", json!({})).is_err(), "nothing selected");
    }
}
