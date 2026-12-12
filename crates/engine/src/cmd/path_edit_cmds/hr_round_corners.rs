//! fork(vector-tools): `path.roundCorners`, Vector's Live Corners on any path (UPSTREAM.md › Live corners on
//! paths). Direct Selection's corner widgets and the options bar's Corner radius field run it.

use serde_json::{Value, json};

use super::edit_path;
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, has_doc, parse_path};
use crate::{Result, Session};

/// More anchors than any real path would list at once.
const MAX_ANCHORS: usize = 100_000;

fn round_corners(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "path.roundCorners";
    let list = p.get("anchors").and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= MAX_ANCHORS);
    let anchors: Vec<[usize; 2]> = list
        .ok_or_else(|| bad(CMD, "`anchors` must list [subpath, knot] pairs"))?
        .iter()
        .map(|a| {
            let n = |i: usize| a.get(i).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
            n(0).zip(n(1)).map(|(s, k)| [s, k]).ok_or_else(|| bad(CMD, "each anchor is [subpath, knot]"))
        })
        .collect::<Result<_>>()?;
    let r = p.get("radius").and_then(Value::as_f64).ok_or_else(|| bad(CMD, "missing `radius`"))?;
    // `from`: the path to round instead of the current one (re-rounding corners rounded before).
    let from = match p.get("from") {
        None | Some(Value::Null) => None,
        Some(v) => Some(parse_path(v).map_err(|e| bad(CMD, e))?),
    };
    // A shape layer keeps its corners live: radii per anchor of its sharp path, which stays what
    // Direct Selection edits, so the same anchors stay selected.
    let shape = (p.get("name").and_then(Value::as_str) == Some("layer") && !p.get("typePath").and_then(Value::as_bool).unwrap_or(false))
        .then(|| crate::vector_cmds::layer_id(s, p).ok())
        .flatten()
        .filter(|id| s.active().and_then(|d| d.doc.layer(*id)).is_some_and(|l| matches!(l.content, photocraft_doc::LayerContent::Shape(_))));
    if let Some(id) = shape {
        let sharp = crate::vector_cmds::with_shape(s, id, "Round Corners", |sh, l| {
            let sharp = crate::hr_live_corners::set_radius(sh, l, &anchors, r).map_err(|e| bad(CMD, e))?;
            sh.live = None;
            sh.psd_raw = None;
            Ok(sharp)
        })?;
        return Ok(json!({"name": "layer", "path": crate::vector_cmds::path_json(&sharp), "anchors": anchors}));
    }
    let mut picked = Vec::new();
    let mut out = edit_path(s, CMD, p, "Round Corners", |path| {
        let base = from.as_ref().unwrap_or(path);
        let (rounded, at) = photocraft_vector::hr_round::round(base, &anchors, r)?;
        *path = rounded;
        picked = at;
        Ok(())
    })?;
    out["anchors"] = json!(picked);
    Ok(out)
}

pub fn specs() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "path.roundCorners",
        label: "Round Corners",
        menu: &[],
        shortcut: None,
        params: r#"{"name":str|"work"|"layer"="work","layer":id?,"anchors":[[subpath,knot],…],"radius":px (0..1000000; each corner capped at what its segments allow; smooth points and open ends stay),"from":path? (round this path instead of the current one, replacing it)} → {name,path,anchors (the rounded corners' new anchors, both ends of each arc, and the other listed anchors)}"#,
        enabled: has_doc,
        run: round_corners,
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::Session;

    #[test]
    fn corners_round_in_one_step_and_bad_input_is_refused() {
        let mut s = Session::new();
        s.execute("file.new", json!({"width": 120, "height": 100, "background": "white"})).unwrap();
        let sq = json!({"subpaths": [{"closed": true, "knots": [[10, 10], [60, 10], [60, 60], [10, 60]]}]});
        s.execute("path.set", json!({"path": sq})).unwrap();
        let r = s.execute("path.roundCorners", json!({"anchors": [[0, 1]], "radius": 10})).unwrap();
        assert_eq!(r["anchors"], json!([[0, 1], [0, 2]]));
        assert_eq!(s.active().unwrap().doc.work_path.as_ref().unwrap().subpaths[0].knots.len(), 5);
        assert_eq!(s.active().unwrap().history.undo_label(), Some("Round Corners"));
        for bad in [
            json!({"anchors": [], "radius": 1}),
            json!({"anchors": [[0, 9]], "radius": 1}),
            json!({"anchors": [[0, 1]], "radius": -1}),
            json!({"anchors": [[0, 1]]}),
        ] {
            assert!(s.execute("path.roundCorners", bad).is_err());
        }
    }
}
