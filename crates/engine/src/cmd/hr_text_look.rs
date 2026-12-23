//! fork(guides-fields-text): the look keys Imagine adds to the type commands' character keys
//! (`type.create`, `type.edit`, `type.setStyle`, character styles; UPSTREAM.md › Text Weight and
//! Stroke): `thickness`, the Weight of a font without a Weight axis.

use photocraft_doc::text::CharStyle;
use serde_json::Value;

/// The range of `thickness`, the font weight scale.
const THICKNESS: std::ops::RangeInclusive<f64> = 1.0..=1000.0;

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
    Ok(())
}

/// Applies the keys to one character style. Returns whether any was present.
pub(crate) fn apply_char(s: &mut CharStyle, p: &Value) -> bool {
    let mut any = false;
    if let Some(v) = p.get("thickness") {
        s.thickness = v.as_f64().filter(|t| THICKNESS.contains(t)).map(|t| t as f32);
        // Weight replaces the Faux Bold an old file has.
        s.faux_bold = false;
        any = true;
    }
    any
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
    fn ink(s: &Session, id: LayerId) -> (i32, f64) {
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
}
