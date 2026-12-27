//! fork(transform): what the Transform panel remembers on a layer (UPSTREAM.md › Transform panel):
//! a pixel layer's pivot, and the position, scale and turn last given to anything else. Kept in
//! the layer's XMP, so `.imagine`, PSD and PSB files hold them.

use crate::Layer;

/// A pixel layer's pivot in its original pixels, once it was transformed by numbers.
pub fn pivot(layer: &Layer) -> Option<[f64; 2]> {
    get_nums::<2>(layer, "hrphoto:pivot")
}

/// Set the pivot (kept in the layer's XMP, which a pixel layer of ours otherwise leaves empty).
pub fn set_pivot(layer: &mut Layer, p: [f64; 2]) {
    set_attr(layer, "hrphoto:pivot", &format!("{:.3},{:.3}", p[0], p[1]));
}

fn packet(attrs: &str) -> String {
    format!(
        "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" {attrs}/></rdf:RDF></x:xmpmeta>"
    )
}

/// Set an attribute of ours in the layer's XMP, keeping whatever else the packet holds.
fn set_attr(layer: &mut Layer, name: &str, value: &str) {
    let key = format!("{name}=\"");
    let attr = format!("{key}{value}\"");
    let next = match layer.xmp.as_deref() {
        Some(x) if x.contains(&key) => {
            let at = x.find(&key).unwrap_or(0);
            let end = x.get(at + key.len()..).and_then(|r| r.find('"')).map_or(x.len(), |e| at + key.len() + e + 1);
            format!("{}{attr}{}", x.get(..at).unwrap_or(""), x.get(end..).unwrap_or(""))
        }
        Some(x) if x.contains("<rdf:Description ") => {
            let ns =
                if x.contains("xmlns:hrphoto=") { String::new() } else { "xmlns:hrphoto=\"https://github.com/highresno/photocraft/ns/1.0/\" ".to_string() };
            x.replacen("<rdf:Description ", &format!("<rdf:Description {ns}{attr} "), 1)
        }
        _ => packet(&attr),
    };
    layer.xmp = Some(std::sync::Arc::from(next));
}

/// The text of an attribute of ours in the layer's XMP.
pub(crate) fn attr<'a>(layer: &'a Layer, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let x = layer.xmp.as_deref()?;
    let rest = x.get(x.find(&key)? + key.len()..)?;
    rest.get(..rest.find('"')?)
}

/// Take an attribute of ours out of the layer's XMP; a packet of ours with nothing left goes.
pub(crate) fn remove_attr(layer: &mut Layer, name: &str) {
    let Some(value) = attr(layer, name) else { return };
    let gone = format!("{name}=\"{value}\"");
    let Some(x) = layer.xmp.as_deref() else { return };
    let next = x.replacen(&format!("{gone} "), "", 1).replacen(&gone, "", 1);
    layer.xmp = (next.replace(" />", "/>") != packet("").replace(" />", "/>")).then(|| std::sync::Arc::from(next));
}

fn get_nums<const N: usize>(layer: &Layer, name: &str) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    let mut parts = attr(layer, name)?.split(',');
    for o in out.iter_mut() {
        *o = parts.next()?.trim().parse().ok().filter(|f: &f64| f.is_finite())?;
    }
    Some(out)
}

/// The pose (x, y, scale %, rotation °) last given to a layer that is not pixels (shapes, text,
/// smart objects, groups): those are moved by transforming them, so their pose is remembered
/// rather than read back.
pub fn stored_pose(layer: &Layer) -> Option<[f64; 4]> {
    get_nums::<4>(layer, "hrphoto:pose")
}

pub fn set_stored_pose(layer: &mut Layer, p: [f64; 4]) {
    // A uniform scale (Free Transform) keeps the height's own share.
    if let (Some(old), Some(mut sh)) = (stored_pose(layer), stored_shape(layer))
        && old[2].abs() > 1e-9
        && p[2].is_finite()
    {
        sh[0] *= p[2] / old[2];
        set_stored_shape(layer, sh);
    }
    set_attr(layer, "hrphoto:pose", &format!("{:.4},{:.4},{:.5},{:.5}", p[0], p[1], p[2], p[3]));
}

/// What a posed object (not pixels) adds to its pose for the Transform panel: its height scale in
/// % (the pose's scale is the width's) and its width and height at 100 %.
pub fn stored_shape(layer: &Layer) -> Option<[f64; 3]> {
    get_nums::<3>(layer, "hrphoto:poseShape")
}

pub fn set_stored_shape(layer: &mut Layer, s: [f64; 3]) {
    set_attr(layer, "hrphoto:poseShape", &format!("{:.5},{:.4},{:.4}", s[0], s[1], s[2]));
}

/// Where a layer's content is (groups: their visible children's), for its centre.
pub fn content_box(l: &Layer) -> photocraft_geom::Rect {
    fn rec(l: &Layer, depth: usize) -> photocraft_geom::Rect {
        match l.children() {
            Some(ch) if depth < 32 && l.frame.is_none() => {
                ch.iter().filter(|c| c.visible).map(|c| rec(c, depth + 1)).fold(photocraft_geom::Rect::EMPTY, |a, b| {
                    if a.is_empty() {
                        b
                    } else if b.is_empty() {
                        a
                    } else {
                        a.union(&b)
                    }
                })
            }
            _ => crate::comps::position_bounds(l),
        }
    }
    rec(l, 0)
}
