//! fork(vector-panels): fill and stroke from the colour chips, as in Vector (UPSTREAM.md › Vector-style path tools
//! and › Fill and stroke chips). While the toolbar is in Vector mode, or a shape tool, a Pen or a
//! path selection tool is in hand ([`vector_context`]), the toolbar's two chips are Vector's Fill
//! and Stroke proxy:
//!
//! - the front chip (the foreground colour) is the fill, the back one (the background colour) the
//!   stroke, drawn as a ring; a fill or stroke that is off shows as None (a red slash);
//! - they show the selected shape's fill and stroke ([`sync`] copies them into the foreground,
//!   background and the next shape's options when the selection or the document changes);
//! - a new foreground or background colour (the chips' Color Picker, the Color and Swatches
//!   panels) recolours the fill or stroke of every selected shape ([`paint_changed`]), and the
//!   next shape takes them too;
//! - Swap swaps fill and stroke, Default makes them white and black, and None turns one off;
//! - a gradient fill shows as its gradient; clicking it opens the Gradient Editor on the shape
//!   ([`open_gradient_editor`]), and the chip's menu has Color, Gradient and None, as
//!   Illustrator's three buttons ([`apply_gradient`]).
//!
//! "Selected shapes" are the selected shape layers and every shape in a selected Vector layer,
//! and with Direct Selection also every shape it has anchors selected on (a marquee over several),
//! as Illustrator colours every object selected on the canvas. The options bar's and the
//! Properties panel's Fill and Stroke reach them all through [`edit_all`], X and D swap and reset
//! fill and stroke on them ([`shortcut`]), and the chips show "?" when they differ ([`shown`]).

use photocraft_doc::{Fill, LayerContent, LayerId};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::shape_paint_ui::paint_param;
use crate::vector_ui::enabled_stroke_width;

fn solid(c: [f32; 4]) -> Fill {
    Fill::Solid(photocraft_doc::Color::rgba(c[0], c[1], c[2], c[3]))
}

/// Whether the colour chips are Fill and Stroke (see the module docs). Never while a mask is the
/// target: then the chips, X, D, the Color Picker and the tool wheel work on the mask's own
/// foreground/background pair and leave the shape's fill and stroke alone (Magnus 2026-12-09).
pub(crate) fn vector_context(app: &PhotocraftApp) -> bool {
    (app.ui.tool_options.hr_vector_toolbar || crate::apply_color::recolours_shapes(app.ui.tool)) && !app.any_mask_targeted()
}

/// The selected shapes (see the module docs) that can be edited, top first, with their paint.
pub(crate) fn targets(app: &PhotocraftApp) -> Vec<(LayerId, Option<Fill>, Option<photocraft_doc::ShapeStroke>)> {
    let Some(st) = app.session.active() else { return Vec::new() };
    let mut sel = st.selected_layers();
    sel.extend(direct_picks(app));
    if sel.is_empty() {
        return Vec::new();
    }
    let doc = &st.doc;
    let mut out = Vec::new();
    for (_, _, l) in doc.walk() {
        let LayerContent::Shape(sh) = &l.content else { continue };
        // fork(vector-effects): not a live vector effect's result (UPSTREAM.md › More live vector effects).
        if photocraft_engine::cmd::hr_vector_fx::is_generated(l) {
            continue;
        }
        let picked = sel.contains(&l.id) || photocraft_engine::hr_vector_layer::owner(doc, l.id).is_some_and(|v| v != l.id && sel.contains(&v));
        let locks = doc.effective_locks(l.id);
        if picked && !(locks.all || locks.pixels) {
            out.push((l.id, sh.fill.clone(), sh.stroke.clone()));
        }
    }
    // `walk` goes bottom to top; the chips show the top one.
    out.reverse();
    out
}

/// The shapes Direct Selection has picked on the canvas (its shape and, after a marquee over
/// several, the others it selected anchors on), while it is the tool in hand.
pub(crate) fn direct_picks(app: &PhotocraftApp) -> Vec<LayerId> {
    if app.ui.tool != crate::state::Tool::DirectSelection {
        return Vec::new();
    }
    let ds = &app.ui.direct_selection;
    ds.target
        .iter()
        .chain(ds.hr_more.iter().map(|(r, _)| r))
        .filter_map(|r| match r {
            crate::direct_select::PathRef::Layer(id) => Some(LayerId(*id)),
            _ => None,
        })
        .collect()
}

fn key_of(app: &PhotocraftApp) -> Option<(u64, u64, Vec<u64>)> {
    let st = app.session.active()?;
    let mut sel: Vec<u64> = st.selected_layers().iter().map(|l| l.0).collect();
    sel.extend(direct_picks(app).iter().map(|l| l.0));
    Some((st.doc.id.0, st.revision, sel))
}

/// Copy the selected shape's fill and stroke into the chips and the next shape's options when the
/// selection or the document changed (not when only the tool did: a colour picked for the next
/// shape stays). Called every frame from the toolbar.
pub(crate) fn sync(app: &mut PhotocraftApp, ctx: &egui::Context) {
    let id = egui::Id::unique("hr-shape-paint-sync");
    let key = key_of(app);
    let last = ctx.data(|d| d.get_temp::<Option<(u64, u64, Vec<u64>)>>(id));
    if last.as_ref() == Some(&key) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, key));
    // The first frame only remembers where things are.
    if last.is_none() || !vector_context(app) || app.ui.text_edit.is_some() {
        return;
    }
    follow(app);
}

/// The top selected shape's fill and stroke become the chips' and the next shape's.
pub(crate) fn follow(app: &mut PhotocraftApp) {
    let Some((id, fill, stroke)) = targets(app).into_iter().next() else { return };
    if !is_line(app, id, fill.as_ref()) {
        adopt(app, fill, stroke);
    }
}

/// An open line without a fill, such as a Pen stroke finished before it closed. Its missing fill and
/// added stroke are its own: the next shape keeps the fill and stroke chosen before it.
fn is_line(app: &PhotocraftApp, id: LayerId, fill: Option<&Fill>) -> bool {
    fill.is_none()
        && app.session.active().and_then(|st| st.doc.layer(id)).is_some_and(
            |l| matches!(&l.content, LayerContent::Shape(sh) if !sh.path.subpaths.is_empty() && sh.path.subpaths.iter().all(|sp| !sp.closed)),
        )
}

/// Make `fill` and `stroke` the chips' and the next shape's fill and stroke (also the Style
/// Picker's click with nothing selected, UPSTREAM.md › Style Picker tool).
pub(crate) fn adopt(app: &mut PhotocraftApp, fill: Option<Fill>, stroke: Option<photocraft_doc::ShapeStroke>) {
    let o = &mut app.ui.tool_options;
    o.shape_fill = fill.is_some();
    match &fill {
        Some(Fill::Solid(c)) => {
            app.session.tools.foreground = crate::shape_paint_ui::rgba_of(c);
            app.ui.tool_options.shape_fill_gradient = None;
        }
        Some(g @ Fill::Gradient { .. }) => app.ui.tool_options.shape_fill_gradient = Some(g.clone()),
        _ => {}
    }
    let o = &mut app.ui.tool_options;
    match stroke.as_ref().filter(|s| s.width > 0.0) {
        Some(s) => {
            o.stroke_width = s.width;
            o.shape_stroke = crate::shape_stroke_ui::StrokeOptions::from(s);
            match &s.paint {
                Fill::Solid(c) => {
                    o.shape_stroke_gradient = None;
                    app.session.tools.background = crate::shape_paint_ui::rgba_of(c);
                }
                g @ Fill::Gradient { .. } => o.shape_stroke_gradient = Some(g.clone()),
                _ => {}
            }
        }
        None => o.stroke_width = 0.0,
    }
}

/// A history key: the picks of one gesture (a Color panel drag) share a step.
fn step_key(app: &mut PhotocraftApp, gesture: Option<String>) -> String {
    match gesture {
        Some(g) => format!("hr-shape-paint-{g}"),
        None => format!("hr-shape-paint-{}", app.ui.alloc_id()),
    }
}

fn report(app: &mut PhotocraftApp, r: Result<(), String>) {
    if let Err(e) = r {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// The foreground (`stroke` false) or background colour just changed: in a vector context, it
/// becomes the fill or stroke of the selected shapes and of the next shape. Returns whether it
/// was a vector context (then the caller leaves shapes alone).
pub(crate) fn paint_changed(app: &mut PhotocraftApp, stroke: bool, gesture: Option<String>) -> bool {
    if !vector_context(app) || app.ui.text_edit.is_some() {
        return false;
    }
    let c = if stroke { app.session.tools.background } else { app.session.tools.foreground };
    let o = &mut app.ui.tool_options;
    if stroke {
        o.shape_stroke_gradient = None;
        o.stroke_width = enabled_stroke_width(o.stroke_width);
    } else {
        o.shape_fill_gradient = None;
        o.shape_fill = true;
    }
    let shapes = targets(app);
    if shapes.is_empty() {
        return true;
    }
    let key = step_key(app, gesture);
    let r = shapes.iter().try_for_each(|(id, fill, st)| {
        // A paint keeps its own opacity; one that already has the colour is left alone.
        let p = if stroke {
            let alpha = match st.as_ref().map(|s| &s.paint) {
                Some(Fill::Solid(k)) => k.alpha,
                _ => 1.0,
            };
            let color = [c[0], c[1], c[2], alpha];
            let width = st.as_ref().map_or(0.0, |s| s.width);
            if width > 0.0 && st.as_ref().is_some_and(|s| s.paint == solid(color)) {
                return Ok(());
            }
            json!({"layer": id.0, "stroke": {"color": color, "width": enabled_stroke_width(width)}, "coalesce": key})
        } else {
            let alpha = match fill {
                Some(Fill::Solid(k)) => k.alpha,
                _ => 1.0,
            };
            let color = [c[0], c[1], c[2], alpha];
            if fill.as_ref() == Some(&solid(color)) {
                return Ok(());
            }
            json!({"layer": id.0, "fill": color, "coalesce": key})
        };
        app.run("shape.edit", p).map(|_| ())
    });
    report(app, r);
    true
}

/// None: turn the fill (or the stroke) off, on the selected shapes and for the next shape.
pub(crate) fn set_none(app: &mut PhotocraftApp, stroke: bool) {
    if stroke {
        app.ui.tool_options.stroke_width = 0.0;
    } else {
        app.ui.tool_options.shape_fill = false;
    }
    let key = step_key(app, None);
    let shapes = targets(app);
    let r = shapes.iter().try_for_each(|(id, fill, st)| {
        let off = if stroke { st.as_ref().is_none_or(|s| s.width <= 0.0) } else { fill.is_none() };
        if off {
            return Ok(());
        }
        let mut p = json!({"layer": id.0, "coalesce": key});
        p[if stroke { "stroke" } else { "fill" }] = Value::Null;
        app.run("shape.edit", p).map(|_| ())
    });
    report(app, r);
}

/// Gradient (Illustrator's Gradient button, the fill chip's menu): when a selected shape's fill is
/// not a gradient, the selected shapes get the current gradient, one gradient running left to
/// right across all of them (`vector.gradientFill`, one History step). Then the Gradient Editor
/// opens on them, where its stops are edited (the Gradient tool's handles edit it on canvas).
pub(crate) fn apply_gradient(app: &mut PhotocraftApp) {
    let shapes = targets(app);
    app.ui.tool_options.shape_fill = true;
    if shapes.iter().any(|(_, f, _)| !matches!(f, Some(Fill::Gradient { .. }))) {
        let bounds = app.session.active().map(|st| {
            shapes
                .iter()
                .filter_map(|(id, ..)| match st.doc.layer(*id).map(|l| &l.content) {
                    Some(LayerContent::Shape(sh)) => sh.path.control_bounds(),
                    _ => None,
                })
                .fold(None::<(f64, f64, f64, f64)>, |acc, b| Some(acc.map_or(b, |a| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))))
        });
        if let Some(Some((x0, y0, x1, y1))) = bounds {
            let o = &app.ui.tool_options;
            let mid = (y0 + y1) / 2.0;
            let p = json!({"layers": shapes.iter().map(|t| t.0.0).collect::<Vec<_>>(), "from": [x0, mid], "to": [x1, mid],
                "style": o.gradient_style, "reverse": o.gradient_reverse, "dither": o.gradient_dither});
            if let Err(e) = app.run("vector.gradientFill", p) {
                return report(app, Err(e));
            }
        }
    }
    open_gradient_editor(app);
}

/// A click on the Fill chip while the selected shape's fill is a gradient: the Gradient Editor
/// on that shape (its real stops, editable), not the Color Picker, which would make it a solid
/// colour. False when the fill is not a gradient (the Color Picker opens as usual).
pub(crate) fn open_gradient_editor(app: &mut PhotocraftApp) -> bool {
    if !vector_context(app) || mixed(app, false) {
        return false;
    }
    let Some((id, Some(Fill::Gradient { .. }), _)) = targets(app).into_iter().next() else { return false };
    // The editor edits the active layer: make the shape active (a Vector layer stays expanded).
    // An active shape with a gradient keeps the selection (the editor edits every selected shape
    // sharing it); otherwise the top shape becomes active.
    let active_ok = app
        .session
        .active()
        .and_then(|st| st.doc.layer(st.active_layer?))
        .is_some_and(|l| matches!(&l.content, LayerContent::Shape(sh) if matches!(sh.fill, Some(Fill::Gradient { .. }))));
    if !active_ok && let Err(e) = app.run("layer.select", json!({"layer": id.0})) {
        report(app, Err(e));
        return false;
    }
    app.ui.panels.gradient_editor = true;
    true
}

/// Default Fill and Stroke, as in Vector: a white fill and a black stroke, on the selected shapes
/// and for the next shape.
pub(crate) fn defaults(app: &mut PhotocraftApp) {
    let (white, black) = ([1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 0.0, 1.0]);
    if let Err(e) = app.run("tools.setColors", json!({"foreground": white, "background": black})) {
        return report(app, Err(e));
    }
    let o = &mut app.ui.tool_options;
    o.shape_fill = true;
    o.shape_fill_gradient = None;
    o.shape_stroke_gradient = None;
    o.stroke_width = enabled_stroke_width(o.stroke_width);
    let key = step_key(app, None);
    let shapes = targets(app);
    let r = shapes.iter().try_for_each(|(id, _, st)| {
        let width = enabled_stroke_width(st.as_ref().map_or(0.0, |s| s.width));
        app.run("shape.edit", json!({"layer": id.0, "fill": white, "stroke": {"color": black, "width": width}, "coalesce": key})).map(|_| ())
    });
    report(app, r);
}

fn swap_shape(id: LayerId, sh: (&Option<Fill>, &Option<photocraft_doc::ShapeStroke>), key: &str) -> Value {
    let (fill, stroke) = sh;
    let stroke = stroke.as_ref().filter(|s| s.width > 0.0);
    let width = stroke.map_or(0.0, |s| s.width);
    let new_fill = stroke.map_or(Value::Null, |s| paint_param(&s.paint));
    let new_stroke = match fill {
        Some(f) => json!({"color": paint_param(f), "width": enabled_stroke_width(width)}),
        None => Value::Null,
    };
    json!({"layer": id.0, "fill": new_fill, "stroke": new_stroke, "coalesce": key})
}

/// The Swap Fill and Stroke button, between the Fill and Stroke chips: the same in the options bar
/// and in Properties › Appearance. True when clicked; then call [`swap`].
pub(crate) fn swap_button(ui: &mut egui::Ui) -> bool {
    crate::icons::button(ui, "arrow-left-right", 22.0, false, tl!("Swap fill and stroke")).clicked()
}

/// Run [`swap`] when its button was `clicked`; an error goes to the status bar.
pub(crate) fn swap_if(app: &mut PhotocraftApp, clicked: bool) {
    if clicked && let Err(e) = swap(app) {
        app.ui.status = e;
        app.ui.status_error = true;
    }
}

/// Swap fill and stroke: on the selected shapes (one History step), and for the next shape.
pub(crate) fn swap(app: &mut PhotocraftApp) -> Result<(), String> {
    let key = step_key(app, None);
    let shapes = targets(app);
    for (id, fill, stroke) in &shapes {
        app.run("shape.edit", swap_shape(*id, (fill, stroke), &key))?;
    }
    let (fg, bg) = (app.session.tools.foreground, app.session.tools.background);
    app.run("tools.setColors", json!({"foreground": bg, "background": fg}))?;
    let o = &mut app.ui.tool_options;
    std::mem::swap(&mut o.shape_fill_gradient, &mut o.shape_stroke_gradient);
    let (had_fill, had_stroke) = (o.shape_fill, o.stroke_width > 0.0);
    o.shape_fill = had_stroke;
    o.stroke_width = if had_fill { enabled_stroke_width(o.stroke_width) } else { 0.0 };
    Ok(())
}

/// The paint fields of a `shape.edit` that every selected shape takes along with the edited one.
const SHARED: [&str; 3] = ["fill", "stroke", "fillRule"];

/// A `shape.edit` from the options bar, the Properties panel or the Fill/Stroke Color Picker on
/// shape `layer`: when `layer` is one of several selected shapes (see the module docs), its fill
/// and stroke changes go to all of them, as one History step, as in Illustrator. A new stroke
/// colour keeps each shape's own stroke width. Geometry (size, radius, sides) stays on `layer`.
pub(crate) fn edit_all(app: &mut PhotocraftApp, mut p: Value) -> Result<Value, String> {
    let Some(primary) = p.get("layer").and_then(Value::as_u64) else { return app.run("shape.edit", p) };
    let shapes = targets(app);
    let shared: Vec<(&str, Value)> = SHARED.iter().filter_map(|k| p.get(*k).map(|v| (*k, v.clone()))).collect();
    if shapes.len() < 2 || shared.is_empty() || !shapes.iter().any(|t| t.0.0 == primary) {
        return app.run("shape.edit", p);
    }
    let key = match p.get("coalesce").and_then(Value::as_str) {
        Some(k) => k.to_string(),
        None => step_key(app, None),
    };
    p["coalesce"] = json!(key);
    let out = app.run("shape.edit", p)?;
    edit_each(app, &shapes, &key, |(id, _, stroke)| {
        if id.0 == primary {
            return None;
        }
        let mut q = json!({});
        for (k, v) in &shared {
            q[*k] = v.clone();
        }
        let stroked = stroke.as_ref().is_some_and(|s| s.width > 0.0);
        if let Some(s) = q.get_mut("stroke").and_then(Value::as_object_mut)
            && s.contains_key("color")
            && stroked
        {
            s.remove("width");
        }
        Some((*id, q))
    })?;
    Ok(out)
}

/// fork(vector-panels): one edit on several selected shapes, as one History step `key`. `params` gives a
/// shape's `shape.edit` fields (`layer` and `coalesce` are added here), or `None` to leave that
/// shape alone. [`edit_all`] (options bar, Properties, Fill/Stroke chips) and the Stroke panel
/// both edit through here; stops at the first error.
pub(crate) fn edit_each<T>(app: &mut PhotocraftApp, shapes: &[T], key: &str, params: impl Fn(&T) -> Option<(LayerId, Value)>) -> Result<(), String> {
    for t in shapes {
        let Some((id, mut q)) = params(t) else { continue };
        q["layer"] = json!(id.0);
        q["coalesce"] = json!(key);
        app.run("shape.edit", q)?;
    }
    Ok(())
}

/// Whether the selected shapes' stroke widths differ (the options bar and Properties then show an
/// empty Stroke width, as Illustrator does).
pub(crate) fn mixed_width(app: &PhotocraftApp) -> bool {
    let shapes = targets(app);
    let w = |s: &Option<photocraft_doc::ShapeStroke>| s.as_ref().map_or(0.0, |s| s.width);
    shapes.split_first().is_some_and(|(first, rest)| rest.iter().any(|t| w(&t.2) != w(&first.2)))
}

/// A Stroke width field that is empty while `mixed`; a typed or scrubbed value then sets every
/// selected shape's width (through [`edit_all`] at the caller).
pub(crate) fn width_field(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, width: f32, mixed: bool) -> egui::Response {
    if !mixed {
        return crate::widgets::value_field(ui, value, range, "px", width);
    }
    let mut v = 0.0;
    let r = crate::widgets::value_field_prec_blank(ui, &mut v, range, "px", width, 2);
    if r.changed() {
        *value = v;
    }
    r
}

fn mixed_flag() -> egui::Id {
    egui::Id::unique("hr-shape-paint-mixed-swatch")
}

/// The next Fill/Stroke swatch drawn (`shape_paint_ui::swatch`) shows "?": the selected shapes'
/// paints differ.
pub(crate) fn mark_mixed(ui: &egui::Ui, mixed: bool) {
    ui.data_mut(|d| d.insert_temp(mixed_flag(), mixed));
}

/// Paint "?" over swatch `r` when [`mark_mixed`] asked for it, and clear the request.
pub(crate) fn paint_mixed(ui: &egui::Ui, r: egui::Rect, radius: f32) {
    let on = ui.data_mut(|d| d.remove_temp::<bool>(mixed_flag())).unwrap_or(false);
    if on {
        // The same "?" as the toolbar chips draw.
        paint_chip(ui.painter(), r, radius, false, &Shown::Mixed, egui::Color32::TRANSPARENT);
    }
}

/// X and D while the chips are Fill and Stroke (see the module docs): swap fill and stroke, or
/// make them white and black, on the selected shapes too. `None` for any other command, or
/// outside a vector context, where the shortcut runs as usual.
pub(crate) fn shortcut(app: &mut PhotocraftApp, id: &str) -> Option<Result<Value, String>> {
    if !vector_context(app) || app.ui.text_edit.is_some() {
        return None;
    }
    match id {
        "tools.swapColors" => Some(swap(app).map(|_| Value::Null)),
        "tools.defaultColors" => {
            defaults(app);
            Some(Ok(Value::Null))
        }
        _ => None,
    }
}

/// What a chip shows: the paint, None (off), or Mixed ("?") when the selected shapes differ.
pub(crate) enum Shown {
    Color([f32; 4]),
    Gradient(Fill),
    None,
    Mixed,
}

/// Whether the selected shapes' fills (`stroke` false) or strokes differ.
pub(crate) fn mixed(app: &PhotocraftApp, stroke: bool) -> bool {
    let shapes = targets(app);
    if shapes.len() < 2 {
        return false;
    }
    let paint = |(_, f, s): &(LayerId, Option<Fill>, Option<photocraft_doc::ShapeStroke>)| {
        if stroke { s.as_ref().filter(|s| s.width > 0.0).map(|s| s.paint.clone()) } else { f.clone() }
    };
    let first = paint(&shapes[0]);
    shapes[1..].iter().any(|t| paint(t) != first)
}

/// The fill (`stroke` false) or stroke the chips show: the next shape's, which [`sync`] keeps
/// equal to the selected shape's, or a selected line's own ([`is_line`]).
pub(crate) fn shown(app: &PhotocraftApp, stroke: bool) -> Shown {
    if vector_context(app) && mixed(app, stroke) {
        return Shown::Mixed;
    }
    if vector_context(app)
        && let Some((id, fill, line)) = targets(app).into_iter().next()
        && is_line(app, id, fill.as_ref())
    {
        return match line.filter(|s| stroke && s.width > 0.0).map(|s| s.paint) {
            Some(Fill::Solid(c)) => Shown::Color(crate::shape_paint_ui::rgba_of(&c)),
            Some(g @ Fill::Gradient { .. }) => Shown::Gradient(g),
            Some(_) => Shown::Color(app.session.tools.background),
            None => Shown::None,
        };
    }
    let o = &app.ui.tool_options;
    let (on, gradient, color) = if stroke {
        (o.stroke_width > 0.0, &o.shape_stroke_gradient, app.session.tools.background)
    } else {
        (o.shape_fill, &o.shape_fill_gradient, app.session.tools.foreground)
    };
    match (on, gradient) {
        (false, _) => Shown::None,
        (true, Some(g)) => Shown::Gradient(g.clone()),
        (true, None) => Shown::Color(color),
    }
}

/// A gradient's colour stops as display colours, for [`crate::widgets::gradient_rounded`].
pub(crate) fn ramp_of(stops: &[(f32, photocraft_doc::Color)]) -> Vec<(f32, egui::Color32)> {
    stops
        .iter()
        .map(|(t, c)| {
            let v = c.to_rgba8();
            (*t, egui::Color32::from_rgba_unmultiplied(v[0], v[1], v[2], v[3]))
        })
        .collect()
}

/// Paint a chip's content into `r` (`round`: a circle): its colour or gradient, or None's white
/// with a red slash.
pub(crate) fn paint_chip(p: &egui::Painter, r: egui::Rect, radius: f32, round: bool, shown: &Shown, danger: egui::Color32) {
    use egui::{Color32, Stroke};
    let fill = |c: Color32| {
        if round {
            p.circle_filled(r.center(), r.width() / 2.0, c);
        } else {
            p.rect_filled(r, radius, c);
        }
    };
    match shown {
        Shown::Color(c) => fill(crate::shape_paint_ui::rgba32(*c)),
        Shown::Gradient(Fill::Gradient { stops, .. }) if !stops.is_empty() => {
            // Clipped to the chip's own shape (rounded box or circle), as a colour chip.
            let radius = if round { r.width() / 2.0 } else { radius };
            crate::widgets::gradient_rounded(p, r, radius, &ramp_of(stops));
        }
        Shown::Gradient(_) => fill(Color32::GRAY),
        Shown::None => {
            fill(crate::hr_tokens::chip::PAPER);
            let s = r.shrink(r.width() * 0.12);
            p.line_segment([s.left_bottom(), s.right_top()], Stroke::new(1.5, danger));
        }
        // Illustrator's "?" for selected objects whose paints differ.
        Shown::Mixed => {
            fill(crate::hr_tokens::chip::PAPER);
            let ink = crate::hr_tokens::chip::MIXED_INK;
            p.text(r.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional((r.height() * 0.6).max(8.0)), ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use photocraft_doc::ShapeLayer;

    fn app_with_shape() -> (PhotocraftApp, LayerId) {
        let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
        app.session.execute("file.new", json!({"width": 64, "height": 48})).unwrap();
        let id = LayerId(app.run("shape.create", json!({"rect": [8, 8, 40, 30], "fill": "#ff0000"})).unwrap()["layer"].as_u64().unwrap());
        app.ui.tool_options.hr_vector_toolbar = true;
        (app, id)
    }

    fn shape(app: &PhotocraftApp, id: LayerId) -> ShapeLayer {
        match &app.session.active().unwrap().doc.layer(id).unwrap().content {
            LayerContent::Shape(sh) => sh.clone(),
            _ => panic!("not a shape"),
        }
    }

    /// In Vector mode the background colour becomes the selected shape's stroke, adding one.
    #[test]
    fn background_strokes_the_selected_shape() {
        let (mut app, id) = app_with_shape();
        app.session.tools.background = [0.0, 0.0, 1.0, 1.0];
        assert!(paint_changed(&mut app, true, None));
        let st = shape(&app, id).stroke.expect("a stroke");
        assert!(st.width > 0.0);
        assert_eq!(st.paint, solid([0.0, 0.0, 1.0, 1.0]));
        assert!(app.ui.tool_options.stroke_width > 0.0, "the next shape is stroked too");
    }

    /// Swap gives the shape its stroke as fill and its fill as stroke.
    #[test]
    fn swap_swaps_the_shape() {
        let (mut app, id) = app_with_shape();
        swap(&mut app).unwrap();
        let sh = shape(&app, id);
        assert!(sh.fill.is_none(), "it had no stroke, so no fill now");
        assert!(sh.stroke.is_some_and(|s| s.width > 0.0));
    }

    /// A stroke colour picked for one of two selected shapes strokes both, each keeping its width,
    /// in one History step.
    #[test]
    fn edit_all_reaches_every_selected_shape() {
        let (mut app, a) = app_with_shape();
        let b = LayerId(
            app.run("shape.create", json!({"rect": [30, 20, 20, 20], "fill": "#00ff00", "stroke": {"width": 7, "color": "#000000"}})).unwrap()["layer"]
                .as_u64()
                .unwrap(),
        );
        app.run("layer.select", json!({"layer": a.0, "mode": "add"})).unwrap();
        let steps = app.session.active().unwrap().history.entries().len();
        edit_all(&mut app, json!({"layer": a.0, "stroke": {"color": [0.0, 0.0, 1.0, 1.0], "width": 3.0}})).unwrap();
        let blue = solid([0.0, 0.0, 1.0, 1.0]);
        assert_eq!(shape(&app, a).stroke.unwrap().paint, blue);
        let sb = shape(&app, b).stroke.unwrap();
        assert_eq!(sb.paint, blue);
        assert!(sb.width > 3.0, "b keeps its own width");
        assert_eq!(app.session.active().unwrap().history.entries().len(), steps + 1, "one History step");
    }

    /// An open Pen stroke has no fill; the next shape still gets the chosen one, as in Illustrator.
    #[test]
    fn an_open_line_leaves_the_next_shapes_fill() {
        let (mut app, _) = app_with_shape();
        let ctx = egui::Context::default();
        sync(&mut app, &ctx);
        let was = app.ui.tool_options.clone();
        let line = json!({"subpaths": [{"closed": false, "knots": [[4, 4], [30, 20], [50, 6]]}]});
        app.run("shape.create", json!({"kind": "path", "path": line, "fill": null, "stroke": {"width": 1, "color": "#ff0000"}})).unwrap();
        sync(&mut app, &ctx);
        assert_eq!(app.ui.tool_options, was);
        assert!(matches!(shown(&app, false), Shown::None), "the chips show the line itself");
        assert!(matches!(shown(&app, true), Shown::Color(_)));
        // A closed shape without a fill is a choice, as before.
        app.run("shape.create", json!({"rect": [8, 8, 20, 20], "fill": null, "stroke": {"width": 3, "color": "#00ff00"}})).unwrap();
        sync(&mut app, &ctx);
        assert!(!app.ui.tool_options.shape_fill);
    }

    /// Outside a vector context nothing changes on the shape.
    #[test]
    fn pixel_mode_leaves_shapes() {
        let (mut app, id) = app_with_shape();
        app.ui.tool_options.hr_vector_toolbar = false;
        app.ui.tool = crate::state::Tool::Brush;
        app.session.tools.background = [0.0, 0.0, 1.0, 1.0];
        assert!(!paint_changed(&mut app, true, None));
        assert!(shape(&app, id).stroke.is_none());
    }

    /// With the shape's mask targeted, X swaps the mask's colours, not the shape's fill and stroke.
    #[test]
    fn a_targeted_mask_keeps_x_off_the_shape() {
        let (mut app, id) = app_with_shape();
        app.run("layer.layerMask.revealAll", json!({})).unwrap();
        assert!(app.ui.mask_target, "the new mask is targeted");
        assert!(!vector_context(&app));
        assert!(shortcut(&mut app, "tools.swapColors").is_none(), "X runs as usual");
        assert!(shape(&app, id).fill.is_some(), "the fill stays");
    }
}
