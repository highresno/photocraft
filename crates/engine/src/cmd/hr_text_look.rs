//! fork(guides-fields-text): the look keys Imagine adds to the type commands' character keys
//! (`type.create`, `type.edit`, `type.setStyle`, character styles; UPSTREAM.md › Text Weight and
//! Stroke): `thickness`, the Weight of a font without a Weight axis; `strokeWidth` and
//! `strokeColor`, the stroke round the letters; and for the whole layer `strokePosition` and
//! `strokeCorners`. Also the shape stroke Convert to Shape makes of them ([`shape_stroke`]).

use photocraft_doc::text::{CharStyle, TextStroke};
use photocraft_doc::{Color, Fill, LineJoin, ShapeStroke, StrokeAlign};
use serde_json::Value;

/// The range of `thickness`, the font weight scale.
const THICKNESS: std::ops::RangeInclusive<f64> = 1.0..=1000.0;
/// The range of `strokeWidth`, in points as shown (`metricsAsShown` divides by the layer's scale).
const STROKE_WIDTH: std::ops::RangeInclusive<f64> = 0.0..=1000.0;
/// The names of `strokePosition` and `strokeCorners`.
pub const POSITIONS: [(StrokeAlign, &str); 3] = [(StrokeAlign::Outside, "outside"), (StrokeAlign::Center, "center"), (StrokeAlign::Inside, "inside")];
pub const CORNERS: [(LineJoin, &str); 3] = [(LineJoin::Round, "round"), (LineJoin::Miter, "miter"), (LineJoin::Bevel, "bevel")];

fn named<T: Copy>(p: &Value, key: &str, names: &[(T, &str)]) -> Option<T> {
    let v = p.get(key)?.as_str()?;
    names.iter().find(|(_, n)| *n == v).map(|(t, _)| *t)
}

/// Whether the `color` of these params is the stroke's (`"colorTarget":"stroke"`): the Color
/// Picker always sends its colour as `color`.
pub(crate) fn color_is_stroke(p: &Value) -> bool {
    p.get("colorTarget").and_then(Value::as_str) == Some("stroke")
}

fn number(p: &Value, key: &str, range: &std::ops::RangeInclusive<f64>) -> Result<(), String> {
    match p.get(key) {
        None => Ok(()),
        Some(v) if v.as_f64().is_some_and(|x| range.contains(&x)) => Ok(()),
        Some(_) => Err(format!("{key} must be between {} and {}", range.start(), range.end())),
    }
}

/// Rejects values out of range or of the wrong type.
pub(crate) fn check(p: &Value) -> Result<(), String> {
    if p.get("thickness").is_some_and(|v| !v.is_null()) {
        number(p, "thickness", &THICKNESS)?;
    }
    number(p, "strokeWidth", &STROKE_WIDTH)?;
    if p.get("strokeColor").is_some_and(|v| crate::type_cmds::color(v).is_none()) {
        return Err("strokeColor must be a colour".into());
    }
    if p.get("strokePosition").is_some() && named(p, "strokePosition", &POSITIONS).is_none() {
        return Err("strokePosition must be \"outside\", \"center\" or \"inside\"".into());
    }
    if p.get("strokeCorners").is_some() && named(p, "strokeCorners", &CORNERS).is_none() {
        return Err("strokeCorners must be \"round\", \"miter\" or \"bevel\"".into());
    }
    Ok(())
}

/// Applies the keys to one character style. Returns whether any was present.
pub fn apply_char(s: &mut CharStyle, p: &Value) -> bool {
    let mut any = false;
    if let Some(v) = p.get("thickness") {
        s.thickness = v.as_f64().filter(|t| THICKNESS.contains(t)).map(|t| t as f32);
        // Weight replaces the Faux Bold an old file has.
        s.faux_bold = false;
        any = true;
    }
    if let Some(v) = p.get("strokeWidth").and_then(Value::as_f64).filter(|v| v.is_finite()) {
        s.stroke_width_pt = v.clamp(0.0, 1_000_000.0) as f32;
        any = true;
    }
    let key = if color_is_stroke(p) { "color" } else { "strokeColor" };
    if let Some(c) = p.get(key).and_then(crate::type_cmds::color) {
        s.stroke_color = c;
        any = true;
    }
    any
}

/// Applies the whole-layer keys. Returns whether any was present.
pub fn apply_layer(s: &mut TextStroke, p: &Value) -> bool {
    let (align, join) = (named(p, "strokePosition", &POSITIONS), named(p, "strokeCorners", &CORNERS));
    s.align = align.unwrap_or(s.align);
    s.join = join.unwrap_or(s.join);
    align.is_some() || join.is_some()
}

/// The shape stroke of text styled `s`, `px_per_pt · scale` pixels to the point, when it has one.
pub(crate) fn shape_stroke(s: &CharStyle, layer: TextStroke, px_per_pt: f32) -> Option<ShapeStroke> {
    let width = s.stroke_width_pt * px_per_pt;
    (width.is_finite() && width > 0.0 && s.stroke_color.alpha > 0.0).then(|| ShapeStroke {
        width,
        paint: Fill::Solid(Color { alpha: 1.0, ..s.stroke_color }),
        opacity: s.stroke_color.alpha.clamp(0.0, 1.0),
        align: layer.align,
        join: layer.join,
        miter_limit: photocraft_text::render::hr_stroke::MITER_LIMIT as f32,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use photocraft_doc::{LayerContent, LayerId};
    use serde_json::json;

    fn typed(s: &mut Session) -> LayerId {
        s.execute("file.new", json!({"width": 300, "height": 120})).unwrap();
        LayerId(s.execute("type.create", json!({"text": "Hello", "x": 20, "y": 80, "size": 48})).unwrap()["layer"].as_u64().unwrap())
    }

    /// The ink's width and total coverage.
    fn ink(s: &Session, id: LayerId) -> (u32, f64) {
        let LayerContent::Text(t) = &s.active().unwrap().doc.layer(id).unwrap().content else { panic!("no text") };
        let c = t.cache.as_ref().unwrap();
        let b = c.content_bounds();
        let mut sum = 0.0;
        for y in b.y0..b.y1 {
            for x in b.x0..b.x1 {
                sum += f64::from(c.pixel(x, y).last().copied().unwrap_or(0.0));
            }
        }
        (b.width(), sum)
    }

    #[test]
    fn weight_changes_the_ink_both_ways_and_a_new_style_resets_it() {
        let mut s = Session::new();
        let id = typed(&mut s);
        let own = ink(&s, id);
        s.execute("type.setStyle", json!({"thickness": 900})).unwrap();
        let heavy = ink(&s, id);
        assert!(heavy.1 > own.1 * 1.2 && heavy.0 > own.0, "{own:?} → {heavy:?}");
        s.execute("type.setStyle", json!({"thickness": 100})).unwrap();
        let light = ink(&s, id);
        assert!(light.1 < own.1 * 0.8 && light.1 > 0.0 && light.0 < own.0, "{own:?} → {light:?}");
        s.execute("type.setStyle", json!({"weight": 400})).unwrap();
        assert_eq!(ink(&s, id), own);
        assert!(s.execute("type.setStyle", json!({"thickness": 5000})).is_err());
    }

    fn text(s: &Session, id: LayerId) -> photocraft_doc::TextLayer {
        let LayerContent::Text(t) = &s.active().unwrap().doc.layer(id).unwrap().content else { panic!("no text") };
        t.clone()
    }

    #[test]
    fn stroke_is_per_letter_and_its_position_per_layer() {
        let mut s = Session::new();
        let id = typed(&mut s);
        let own = ink(&s, id);
        s.execute("type.setStyle", json!({"range": [0, 2], "strokeWidth": 4, "strokeColor": "#ff0000"})).unwrap();
        let t = text(&s, id);
        let widths: Vec<f32> = t.char_runs().iter().map(|r| r.style.stroke_width_pt).collect();
        assert_eq!(widths, [4.0, 0.0]);
        let outside = ink(&s, id);
        assert!(outside.1 > own.1);
        // Inside the letters nothing sticks out.
        s.execute("type.setStyle", json!({"strokePosition": "inside", "strokeCorners": "bevel"})).unwrap();
        // (the edge pixels are softened a second time, so a font may show one more).
        assert!(ink(&s, id).0 <= own.0 + 1);
        // The Color Picker's way of setting the colour leaves the letters' own.
        s.execute("type.setStyle", json!({"colorTarget": "stroke", "color": "#00ff00"})).unwrap();
        let st = text(&s, id).char_runs()[0].style.clone();
        assert_eq!((st.stroke_color.to_rgba8(), st.color.to_rgba8()), ([0, 255, 0, 255], [0, 0, 0, 255]));
        for bad in [json!({"strokeWidth": -1}), json!({"strokeWidth": "x"}), json!({"strokePosition": "up"}), json!({"strokeCorners": 3})] {
            assert!(s.execute("type.setStyle", bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn convert_to_shape_keeps_the_look_of_weight_and_stroke() {
        let flat = |s: &Session| photocraft_compose::flatten(&s.active().unwrap().doc);
        for params in [
            json!({"thickness": 800, "strokeWidth": 5, "strokeColor": "#ff0000"}),
            // Only some letters: one shape per look.
            json!({"range": [1, 3], "strokeWidth": 3, "strokeColor": "#0000ff"}),
        ] {
            let mut s = Session::new();
            let id = typed(&mut s);
            s.execute("type.setStyle", params.clone()).unwrap();
            let before = flat(&s);
            s.execute("type.convertToShape", json!({})).unwrap();
            assert!(!matches!(s.active().unwrap().doc.layer(id).unwrap().content, LayerContent::Text(_)));
            let after = flat(&s);
            let diff: f32 =
                before.px.iter().zip(&after.px).map(|(a, b)| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f32>()).sum::<f32>() / before.px.len() as f32;
            assert!(diff < 0.015, "{params}: mean diff {diff}");
        }
    }
}
