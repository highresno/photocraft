//! fork(pixel-effects): Puppet Warp and Perspective Warp as live effects in Effects › Pixel › Distort
//! (Magnus 2026-12-19; UPSTREAM.md › Puppet and Perspective Warp effects). They left the Edit menu.
//!
//! Each keeps its pins or planes in document pixels and re-runs on the layer's pixels, like every
//! live effect. `intensity` (0–100, default 100) moves every pin and plane corner from where it
//! started (`src`) toward where it was dragged (`dst`): 0 gives back the original picture. The
//! warping itself is upstream's (`distort_cmds`, `photocraft_algo::puppet` / `perspective`).

use photocraft_algo::perspective::Plane;
use photocraft_algo::puppet::PuppetWarp;
use photocraft_algo::transform::Interp;
use photocraft_doc::{LayerContent, SmartFilter};
use photocraft_raster::Surface;
use serde_json::{Value, json};

use crate::commands::CommandSpec;
use crate::{EngineError, Result, Session};

pub const PUPPET: &str = "filter.distort.hrPuppetWarp";
pub const PERSPECTIVE: &str = "filter.distort.hrPerspectiveWarp";

/// The share of the warp shown: `intensity` / 100, clamped to 0..1.
pub fn intensity(p: &Value) -> f64 {
    (p.get("intensity").and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(100.0) / 100.0).clamp(0.0, 1.0)
}

fn lerp(a: [f64; 2], b: [f64; 2], k: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}

/// The Puppet Warp of `p` (pins in document pixels, `pins` missing or not a list = none), with
/// its pins moved back toward where they started by `intensity`.
pub fn puppet(p: &Value) -> Result<PuppetWarp> {
    let mut clean = p.clone();
    if let Some(o) = clean.as_object_mut()
        && !o.get("pins").is_some_and(Value::is_array)
    {
        o.remove("pins");
    }
    let mut w = crate::distort_cmds::puppet_params(PUPPET, &clean)?;
    let k = intensity(p);
    for pin in &mut w.pins {
        pin.dst = lerp(pin.src, pin.dst, k);
        pin.rotate = pin.rotate.map(|r| r * k);
    }
    Ok(w)
}

/// The planes of `p` as stored (no intensity); empty when there are none.
pub fn stored_planes(p: &Value) -> Vec<Plane> {
    p.get("planes").and_then(|v| serde_json::from_value::<Vec<Plane>>(v.clone()).ok()).unwrap_or_default()
}

/// The Perspective Warp planes of `p` with their corners moved back toward where they started by
/// `intensity`. `None` when there is no plane, or one is not a quad.
pub fn perspective(p: &Value) -> Option<Vec<Plane>> {
    let k = intensity(p);
    let planes: Vec<Plane> = stored_planes(p)
        .into_iter()
        .map(|mut q| {
            for (d, s) in q.dst.iter_mut().zip(q.src) {
                *d = lerp(s, *d, k);
            }
            q
        })
        .collect();
    crate::distort_cmds::perspective_params(PERSPECTIVE, &json!({"planes": planes})).ok()
}

/// Live-stack hook: the warped `surf`, or `None` for other ids. A warp that can't be drawn
/// (degenerate plane, pins stretched too far) leaves the pixels as they are.
pub fn apply_to_surface(id: &str, params: &Value, surf: &Surface) -> Option<Surface> {
    match id {
        PUPPET => {
            let Ok(w) = puppet(params) else { return Some(surf.clone()) };
            Some(crate::distort_cmds::puppet_surface(surf, &w, Interp::Bicubic).unwrap_or_else(|| surf.clone()))
        }
        PERSPECTIVE => Some(match perspective(params) {
            Some(planes) => crate::distort_cmds::perspective_surface(surf, &planes, Interp::Bicubic),
            None => surf.clone(),
        }),
        _ => None,
    }
}

/// One plane over `b`, not yet warped.
pub fn plane_over(b: photocraft_geom::Rect) -> Plane {
    let (x0, y0, x1, y1) = (f64::from(b.x0), f64::from(b.y0), f64::from(b.x1), f64::from(b.y1));
    Plane::identity([[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn run(s: &mut Session, p: &Value, cmd: &'static str) -> Result<Value> {
    if cmd == PUPPET {
        puppet(p)?;
    }
    let id = crate::commands::layer_param(s, p)?;
    let channels = crate::color_channels::target(s, p)?;
    let label = if cmd == PUPPET { "Puppet Warp" } else { "Perspective Warp" };
    s.edit(label, |doc, _| {
        let selection = doc.selection.clone();
        let locks = doc.effective_locks(id);
        let canvas = crate::artboard_cmds::hr_canvas::rect(doc, Some(id));
        let l = doc.layer(id).ok_or(EngineError::NoLayer(id))?;
        if locks.all || locks.pixels {
            return Err(EngineError::Other(format!("Could not complete your request because the layer \"{}\" is locked", l.name)));
        }
        let mut params = crate::fx_layer_cmds::live_params(p, channels);
        // A new Perspective Warp starts with one plane over the layer's pixels, ready to warp.
        if cmd == PERSPECTIVE && stored_planes(&params).is_empty() {
            let own = match &l.content {
                LayerContent::Raster(surf) => surf.content_bounds(),
                _ => photocraft_geom::Rect::default(),
            };
            let b = if own.is_empty() { canvas } else { own };
            if let Some(o) = params.as_object_mut() {
                o.insert("planes".into(), json!([plane_over(b)]));
            }
        }
        let smart = matches!(l.content, LayerContent::Smart(_));
        let live = crate::fx_layer_cmds::goes_live(l, p);
        let sf = SmartFilter { command: cmd.to_string(), params, blend: photocraft_color::BlendMode::Normal, opacity: 1.0, visible: true };
        if live {
            crate::fx_layer_cmds::add_live_filter(doc, id, sf, selection.as_ref())
        } else if smart {
            crate::smart_cmds::add_smart_filter(doc, id, sf, selection.as_ref())
        } else {
            Err(EngineError::Other(format!("{label} can't go on this layer")))
        }
    })?;
    Ok(json!({"layer": id.0, "changed": true}))
}

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: PUPPET,
            label: "Puppet Warp",
            menu: &["Filter", "Distort"],
            shortcut: None,
            params: r##"{"intensity":0..100=100,"mode":"rigid|normal|distort"="normal","density":"fewer|normal|more"="normal","expansion":-50..50=2,"showMesh":bool=true,"pins":json} (pins: [{"src":[x,y],"dst":[x,y]}] in document pixels, src where the pin was put, dst where it was dragged; intensity 0 puts every pin back where it started)"##,
            enabled: crate::filters::has_filterable_layer,
            journal: true,
            run: |s, p| run(s, p, PUPPET),
        },
        CommandSpec {
            id: PERSPECTIVE,
            label: "Perspective Warp",
            menu: &["Filter", "Distort"],
            shortcut: None,
            params: r##"{"intensity":0..100=100,"planes":json} (planes: [{"src":[[x,y],[x,y],[x,y],[x,y]],"dst":[...]}] in document pixels, corners clockwise from top-left; corners at the same src are joined; none = one plane over the layer's pixels; intensity 0 puts every corner back where it started)"##,
            enabled: crate::filters::has_filterable_layer,
            journal: true,
            run: |s, p| run(s, p, PERSPECTIVE),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Intensity moves pins and corners between where they started and where they were dragged.
    #[test]
    fn intensity_blends_toward_the_original() {
        let p = json!({"intensity": 50, "pins": [{"src": [10, 10], "dst": [30, 10]}]});
        let w = puppet(&p).unwrap();
        assert!(w.pins[0].dst[0] > 10.0 && w.pins[0].dst[0] < 30.0);
        let none = puppet(&json!({"intensity": 0, "pins": [{"src": [10, 10], "dst": [30, 10]}]})).unwrap();
        assert!(none.is_identity());
        let q = plane_over(photocraft_geom::Rect::new(0, 0, 100, 100));
        let mut moved = q.clone();
        moved.dst[0] = [20.0, 20.0];
        let planes = perspective(&json!({"intensity": 0, "planes": [moved]})).unwrap();
        assert_eq!(planes[0].dst, q.src);
    }

    /// No pins (a new Puppet Warp) and a missing or broken pin list leave the picture alone.
    #[test]
    fn a_new_puppet_warp_changes_nothing() {
        let surf = Surface::new(photocraft_color::PixelFormat::RGBA8);
        for p in [json!({}), json!({"pins": null}), json!({"pins": "x"})] {
            assert!(apply_to_surface(PUPPET, &p, &surf).is_some(), "{p}");
        }
        assert!(apply_to_surface(PERSPECTIVE, &json!({"planes": []}), &surf).is_some());
    }
}
