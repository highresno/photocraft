//! fork(colour): the Style Picker tool's engine side (UPSTREAM.md › Style Picker tool), Illustrator's
//! Eyedropper on objects.
//!
//! `vector.copyStyle` copies the look of one layer onto others in one History step:
//!
//! - from a vector shape: its fill (colour or gradient), its stroke (paint, width, dashes, caps,
//!   joins, alignment) and the layer opacity; a type layer it lands on takes the fill colour;
//! - from a type layer: its colour, as the fill of shapes and the colour of other type layers;
//! - with `"color"` instead of `"from"`: that colour as fill / text colour (Shift-click).
//!
//! Targets are the named layers or the selected ones; a Vector layer stands for every shape in
//! it. Locked layers and the source itself are left out.

use photocraft_doc::{Color, Document, Fill, Layer, LayerContent, LayerId, ShapeStroke};
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::hr_vector_layer::is_vector_layer;
use crate::vector_cmds::{bad, refresh_shape};
use crate::{EngineError, Result, Session};

const COPY: &str = "vector.copyStyle";

/// How deep a Vector layer's groups are searched for shapes.
const MAX_DEPTH: usize = 32;

/// What gets copied.
#[derive(Clone, Debug)]
enum Style {
    Shape(Box<ShapeStyle>),
    Color(Color),
}

/// A shape's paint, boxed in [`Style`] so the enum stays small.
#[derive(Clone, Debug)]
struct ShapeStyle {
    fill: Option<Fill>,
    stroke: Option<ShapeStroke>,
    opacity: f32,
}

/// The text colour a fill stands for: a solid colour, or a gradient's first stop.
fn color_of(fill: &Fill) -> Option<Color> {
    match fill {
        Fill::Solid(c) => Some(*c),
        Fill::Gradient { stops, .. } => stops.first().map(|(_, c)| *c),
        _ => None,
    }
}

fn style_of(l: &Layer) -> Option<Style> {
    match &l.content {
        LayerContent::Shape(sh) => Some(Style::Shape(Box::new(ShapeStyle { fill: sh.fill.clone(), stroke: sh.stroke.clone(), opacity: l.opacity }))),
        LayerContent::Text(t) => Some(Style::Color(t.runs.first().map_or(t.color, |r| r.style.color))),
        _ => None,
    }
}

/// The shapes and type layers `id` stands for (a Vector layer: everything in it), into `out`.
fn collect(l: &Layer, depth: usize, out: &mut Vec<LayerId>) {
    if depth > MAX_DEPTH {
        return;
    }
    match &l.content {
        LayerContent::Shape(_) | LayerContent::Text(_) => out.push(l.id),
        LayerContent::Group(g) if depth > 0 || is_vector_layer(l) => g.children.iter().for_each(|c| collect(c, depth + 1, out)),
        _ => {}
    }
}

fn ids(cmd: &str, v: &Value) -> Result<Vec<LayerId>> {
    let a = v.as_array().ok_or_else(|| bad(cmd, "`to` is a list of layer ids"))?;
    a.iter().map(|x| x.as_u64().map(LayerId).ok_or_else(|| bad(cmd, "`to` is a list of layer ids"))).collect()
}

fn rgba(cmd: &str, v: &Value) -> Result<Color> {
    let a = v.as_array().filter(|a| a.len() == 3 || a.len() == 4).ok_or_else(|| bad(cmd, "`color` is [r,g,b,a?] in 0..1"))?;
    let mut c = [0.0f32, 0.0, 0.0, 1.0];
    for (i, x) in a.iter().enumerate() {
        let x = x.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(cmd, "`color` is [r,g,b,a?] in 0..1"))?;
        if let Some(slot) = c.get_mut(i) {
            *slot = (x as f32).clamp(0.0, 1.0);
        }
    }
    Ok(Color::rgba(c[0], c[1], c[2], c[3]))
}

fn apply(doc: &Document, l: &mut Layer, style: &Style) -> bool {
    let mode = doc.mode;
    match (&mut l.content, style) {
        (LayerContent::Shape(sh), Style::Shape(st)) => {
            let ShapeStyle { fill, stroke, opacity } = &**st;
            sh.fill = fill.clone().map(|f| f.in_mode(mode));
            sh.stroke = stroke.clone().map(|mut s| {
                s.paint = s.paint.in_mode(mode);
                s
            });
            sh.psd_raw = None;
            refresh_shape(doc, sh);
            l.opacity = *opacity;
            true
        }
        (LayerContent::Shape(sh), Style::Color(c)) => {
            sh.fill = Some(Fill::Solid(c.in_mode(mode)));
            sh.psd_raw = None;
            refresh_shape(doc, sh);
            true
        }
        (LayerContent::Text(t), style) => {
            let c = match style {
                Style::Color(c) => Some(*c),
                Style::Shape(st) => st.fill.as_ref().and_then(color_of),
            };
            let Some(c) = c.map(|c| c.in_mode(mode)) else { return false };
            t.color = c;
            t.runs.iter_mut().for_each(|r| r.style.color = c);
            t.psd_raw = None;
            crate::type_cmds::refresh(doc, t);
            true
        }
        _ => false,
    }
}

fn copy_style(s: &mut Session, p: &Value) -> Result<Value> {
    let st = s.active().ok_or(EngineError::NoDocument)?;
    let doc = &st.doc;
    let from = p.get("from").and_then(Value::as_u64).map(LayerId);
    let style = match (from, p.get("color")) {
        (Some(id), _) => style_of(doc.layer(id).ok_or(EngineError::NoLayer(id))?).ok_or_else(|| bad(COPY, "`from` is not a vector shape or a type layer"))?,
        (None, Some(c)) => Style::Color(rgba(COPY, c)?),
        (None, None) => return Err(bad(COPY, "give `from` (a layer) or `color`")),
    };
    let named = match p.get("to") {
        Some(v) => ids(COPY, v)?,
        None => st.selected_layers(),
    };
    let mut targets = Vec::new();
    for id in named {
        let l = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
        collect(l, 0, &mut targets);
    }
    targets.retain(|id| {
        let locks = doc.effective_locks(*id);
        Some(*id) != from && !(locks.all || locks.pixels)
    });
    targets.dedup();
    if targets.is_empty() {
        return Err(bad(COPY, "no unlocked vector shape or type layer to copy the style to"));
    }
    let changed = s.edit("Copy Style", |doc, _| {
        let snapshot = doc.clone();
        let mut changed = Vec::new();
        for id in &targets {
            if let Some(l) = doc.layer_mut(*id)
                && apply(&snapshot, l, &style)
            {
                changed.push(id.0);
            }
        }
        Ok(changed)
    })?;
    Ok(json!({"layers": changed}))
}

fn has_doc(s: &Session) -> std::result::Result<(), String> {
    s.active().map(|_| ()).ok_or_else(|| "no document".to_string())
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: COPY,
        label: "Copy Style",
        menu: &[],
        shortcut: None,
        params: r#"{"from":id? (a vector shape: fill, stroke and opacity; a type layer: its colour),"color":[r,g,b,a?]? (instead of from: this colour as fill / text colour),"to":[id,…]? (default the selected layers; a Vector layer means all its shapes)} (one History step; locked layers and the source are skipped) → {layers}"#,
        enabled: has_doc,
        run: copy_style,
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use photocraft_doc::{Fill, LayerContent, LayerId};
    use serde_json::json;

    use crate::Session;

    #[test]
    fn copies_fill_and_stroke_onto_the_target() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 100, "height": 100, "background": "white"})).unwrap();
        let a = s.execute("shape.create", json!({"rect": [10, 10, 30, 30], "fill": "#ff0000", "stroke": {"width": 7, "color": "#0000ff"}})).unwrap()["layer"]
            .as_u64()
            .unwrap();
        let b = s.execute("shape.create", json!({"rect": [50, 50, 30, 30], "fill": "#00ff00"})).unwrap()["layer"].as_u64().unwrap();
        s.execute("vector.copyStyle", json!({"from": a, "to": [b]})).unwrap();
        let doc = &s.active().unwrap().doc;
        let (LayerContent::Shape(sa), LayerContent::Shape(sb)) = (&doc.layer(LayerId(a)).unwrap().content, &doc.layer(LayerId(b)).unwrap().content) else {
            panic!()
        };
        assert_eq!(sa.fill, sb.fill);
        assert_eq!(sa.stroke.as_ref().map(|s| s.width), sb.stroke.as_ref().map(|s| s.width));
        assert!(matches!(sb.fill, Some(Fill::Solid(_))));
    }

    #[test]
    fn bad_params_are_errors() {
        let mut s = Session::new();
        assert!(s.execute("vector.copyStyle", json!({})).is_err());
        s.execute("file.new", json!({"width": 10, "height": 10, "background": "white"})).unwrap();
        assert!(s.execute("vector.copyStyle", json!({})).is_err());
        assert!(s.execute("vector.copyStyle", json!({"color": "red"})).is_err());
        assert!(s.execute("vector.copyStyle", json!({"from": 999})).is_err());
        assert!(s.execute("vector.copyStyle", json!({"color": [1, 0, 0], "to": "x"})).is_err());
    }
}
