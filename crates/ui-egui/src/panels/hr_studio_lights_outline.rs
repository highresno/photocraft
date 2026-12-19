//! fork(pixel-effects): Studio Lights' outline on the image (UPSTREAM.md › Light effects review).
//! With the light's handles (the lamp and where it points, from `hr_fx_handles`), a line shows
//! the area the picked light reaches: a spotlight's cone where it meets the picture, a point
//! light's reach round the lamp. Infinite lights have none. The maths follow the render's
//! (`photocraft_algo::render`): the lamp stands `lightZ` × the short side above the picture.

use serde_json::{Map, Value};

use super::hr_fx_handles::{bounds, to_doc};

const LIGHTING: &str = "filter.render.lightingEffects";
/// Points on the outline.
const STEPS: usize = 72;

/// The outline in document points, or `None` when this isn't Studio Lights or the light has none.
pub(crate) fn outline(f: &Map<String, Value>) -> Option<Vec<[f64; 2]>> {
    if f.get("__command").and_then(Value::as_str) != Some(LIGHTING) {
        return None;
    }
    let b = bounds(f)?;
    let num = |k: &str, d: f64| f.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(d);
    let short = (b[2] - b[0]).min(b[3] - b[1]).max(1.0);
    let lamp = to_doc(b, num("lightX", 0.25), num("lightY", 0.2));
    let ring = |c: [f64; 2], r: f64| {
        (0..=STEPS)
            .map(|k| {
                let a = k as f64 / STEPS as f64 * std::f64::consts::TAU;
                [c[0] + r * a.cos(), c[1] + r * a.sin()]
            })
            .collect::<Vec<_>>()
    };
    match f.get("lightType").and_then(Value::as_str).unwrap_or("spot") {
        "point" => Some(ring(lamp, (num("radius", 0.8) * short).max(1.0))),
        "spot" => {
            let z = num("lightZ", 0.6).max(0.0) * short;
            let tgt = to_doc(b, num("targetX", 0.5), num("targetY", 0.55));
            let axis = norm([tgt[0] - lamp[0], tgt[1] - lamp[1], -z])?;
            // Two directions across the axis, to turn it by the cone's angle all round.
            let up = if axis[2].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
            let u = norm(cross(axis, up))?;
            let v = cross(axis, u);
            let cone = num("cone", 45.0).clamp(1.0, 89.0).to_radians();
            // How far a ray may go before it counts as "never meets the picture".
            let far = short * 4.0;
            let pts = (0..=STEPS)
                .map(|k| {
                    let a = k as f64 / STEPS as f64 * std::f64::consts::TAU;
                    let (s, c) = a.sin_cos();
                    let d = [0, 1, 2].map(|i| axis[i] * cone.cos() + (u[i] * c + v[i] * s) * cone.sin());
                    // Where the ray from the lamp meets the picture (z = 0), or as far as it goes.
                    let t = if d[2] < -1e-6 { (z / -d[2]).min(far) } else { far };
                    [lamp[0] + d[0] * t, lamp[1] + d[1] * t]
                })
                .collect();
            Some(pts)
        }
        _ => None,
    }
}

fn norm(v: [f64; 3]) -> Option<[f64; 3]> {
    let m = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (m.is_finite() && m > 1e-9).then(|| [v[0] / m, v[1] / m, v[2] / m])
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn fields(kind: &str) -> Map<String, Value> {
        let mut f = Map::new();
        f.insert("__command".into(), json!(LIGHTING));
        f.insert("__bounds".into(), json!([0.0, 0.0, 400.0, 300.0]));
        f.insert("lightType".into(), json!(kind));
        f
    }

    #[test]
    fn a_spot_outline_surrounds_its_target_and_widens_with_the_cone() {
        let mut f = fields("spot");
        let narrow = outline(&f).expect("spot outline");
        let tgt = to_doc([0.0, 0.0, 400.0, 300.0], 0.5, 0.55);
        let xs = |p: &[[f64; 2]]| (p.iter().map(|q| q[0]).fold(f64::MAX, f64::min), p.iter().map(|q| q[0]).fold(f64::MIN, f64::max));
        let (lo, hi) = xs(&narrow);
        assert!(lo < tgt[0] && tgt[0] < hi, "{lo}..{hi} misses {tgt:?}");
        f.insert("cone".into(), json!(20.0));
        let (lo2, hi2) = xs(&outline(&f).expect("spot outline"));
        assert!(hi2 - lo2 < hi - lo, "a narrower cone should light a smaller area");
    }

    #[test]
    fn infinite_lights_and_other_effects_have_no_outline() {
        assert!(outline(&fields("infinite")).is_none());
        let mut f = fields("spot");
        f.insert("__command".into(), json!("filter.render.relight"));
        assert!(outline(&f).is_none());
        assert!(outline(&fields("point")).is_some());
    }
}
