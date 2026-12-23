//! fork(vector-tools): Join and Cut at Selected Anchor Points, as in Vector (Illustrator) (UPSTREAM.md ›
//! Contextual task bar).
//!
//! - `path.join`: two selected open end points are connected (the two ends of one subpath close
//!   it); end points at the same place merge into one anchor. With no two end points given, every
//!   open subpath that holds a selected anchor (all of them without `anchors`) closes.
//! - `path.cutAtAnchors`: the path is cut at each selected anchor (a closed subpath opens, an open
//!   one splits), open end points skipped.
//!
//! Each is one History step.

use photocraft_doc::{Knot, Path, Subpath};
use serde_json::Value;

use super::edit_path;
use super::hr_cut::cut;
use crate::commands::CommandSpec;
use crate::vector_cmds::{bad, has_doc};
use crate::{Result, Session};

const JOIN: &str = "path.join";
const CUT: &str = "path.cutAtAnchors";

/// More anchors than any real selection; a longer list is refused.
const MAX_ANCHORS: usize = 100_000;

/// End points closer than this merge into one anchor.
const SAME: f64 = 0.01;

/// The `anchors` param: `[[subpath, knot], …]`, or `None` when absent.
fn anchors(cmd: &str, p: &Value) -> Result<Option<Vec<[usize; 2]>>> {
    let Some(v) = p.get("anchors").filter(|v| !v.is_null()) else { return Ok(None) };
    let list = v.as_array().ok_or_else(|| bad(cmd, "`anchors` must be a list of [subpath, knot]"))?;
    if list.len() > MAX_ANCHORS {
        return Err(bad(cmd, "too many anchors"));
    }
    let pair = |e: &Value| -> Option<[usize; 2]> {
        let a = e.as_array().filter(|a| a.len() == 2)?;
        let n = |i: usize| a.get(i).and_then(Value::as_u64).and_then(|v| usize::try_from(v).ok());
        Some([n(0)?, n(1)?])
    };
    list.iter().map(|e| pair(e).ok_or_else(|| bad(cmd, "`anchors` must be a list of [subpath, knot]"))).collect::<Result<Vec<_>>>().map(Some)
}

fn reversed(knots: &[Knot]) -> Vec<Knot> {
    knots.iter().rev().map(|k| Knot { in_ctrl: k.out_ctrl, out_ctrl: k.in_ctrl, ..*k }).collect()
}

fn near(a: &Knot, b: &Knot) -> bool {
    (a.anchor.x - b.anchor.x).hypot(a.anchor.y - b.anchor.y) < SAME
}

/// `[s, k]` as an end point of an open subpath: `(s, true)` for its start, `(s, false)` its end.
fn end_point(path: &Path, [s, k]: [usize; 2]) -> Option<(usize, bool)> {
    let sp = path.subpaths.get(s).filter(|sp| !sp.closed && sp.knots.len() >= 2)?;
    if k == 0 {
        Some((s, true))
    } else if k + 1 == sp.knots.len() {
        Some((s, false))
    } else {
        None
    }
}

/// Closes subpath `s`, merging its two ends when they meet.
fn close(path: &mut Path, s: usize) {
    let Some(sp) = path.subpaths.get_mut(s) else { return };
    if sp.closed || sp.knots.len() < 2 {
        return;
    }
    let n = sp.knots.len();
    if sp.knots.len() > 2
        && let (Some(first), Some(last)) = (sp.knots.first(), sp.knots.last())
        && near(first, last)
    {
        let in_ctrl = last.in_ctrl;
        sp.knots.truncate(n - 1);
        if let Some(first) = sp.knots.first_mut() {
            first.in_ctrl = in_ctrl;
        }
    }
    sp.closed = true;
}

pub(super) fn join(path: &mut Path, sel: Option<&[[usize; 2]]>) -> std::result::Result<(), String> {
    let mut ends: Vec<(usize, bool)> = sel.unwrap_or(&[]).iter().filter_map(|a| end_point(path, *a)).collect();
    ends.sort_unstable();
    ends.dedup();
    if let [(a, a_start), (b, b_start)] = ends[..] {
        if a == b {
            close(path, a);
            return Ok(());
        }
        let (Some(sa), Some(sb)) = (path.subpaths.get(a).cloned(), path.subpaths.get(b).cloned()) else { return Err("no such subpath".into()) };
        // A runs into its selected end, B runs out of its selected end.
        let mut knots = if a_start { reversed(&sa.knots) } else { sa.knots.clone() };
        let tail = if b_start { sb.knots.clone() } else { reversed(&sb.knots) };
        let mut tail = tail.into_iter();
        if let (Some(last), Some(first)) = (knots.last_mut(), tail.clone().next())
            && near(last, &first)
        {
            last.out_ctrl = first.out_ctrl;
            tail.next();
        }
        knots.extend(tail);
        if let Some(t) = path.subpaths.get_mut(a) {
            *t = Subpath { closed: false, knots, op: sa.op };
        }
        path.subpaths.remove(b);
        return Ok(());
    }
    // Otherwise close the open subpaths that hold a selected anchor (all without a selection).
    let open: Vec<usize> = (0..path.subpaths.len())
        .filter(|s| path.subpaths.get(*s).is_some_and(|sp| !sp.closed && sp.knots.len() >= 2))
        .filter(|s| sel.is_none_or(|sel| sel.is_empty() || sel.iter().any(|a| a[0] == *s)))
        .collect();
    if open.is_empty() {
        return Err("select two end points of open paths, or an open path, to join".into());
    }
    for s in open {
        close(path, s);
    }
    Ok(())
}

fn cut_at(path: &mut Path, sel: &[[usize; 2]]) -> std::result::Result<(), String> {
    // By position: each cut renumbers the anchors after it.
    let at = |p: &Path, [s, k]: [usize; 2]| p.subpaths.get(s).and_then(|sp| sp.knots.get(k)).map(|k| k.anchor);
    let points: Vec<_> = sel.iter().filter_map(|a| at(path, *a)).collect();
    let mut cuts = 0;
    for q in points {
        let found = (0..path.subpaths.len()).find_map(|s| {
            let sp = path.subpaths.get(s)?;
            let k = sp.knots.iter().position(|k| (k.anchor.x - q.x).hypot(k.anchor.y - q.y) < SAME)?;
            // An open end point has nothing to cut.
            (sp.closed || (k > 0 && k + 1 < sp.knots.len())).then_some([s, k])
        });
        if let Some(r) = found
            && cut(path, r).is_ok()
        {
            cuts += 1;
        }
    }
    if cuts == 0 { Err("select anchor points that are not the ends of an open path".into()) } else { Ok(()) }
}

fn path_join(s: &mut Session, p: &Value) -> Result<Value> {
    let sel = anchors(JOIN, p)?;
    // `append`: another shape's path, added before joining, so end points on two shapes join.
    let extra = match p.get("append").filter(|v| !v.is_null()) {
        Some(v) => Some(crate::vector_cmds::parse_path(v).map_err(|e| bad(JOIN, e))?),
        None => None,
    };
    // fork(vector-tools): both paths keep their widths (UPSTREAM.md › Width tool).
    let _widths = match (p.get("layer").and_then(Value::as_u64), p.get("appendLayer").and_then(Value::as_u64)) {
        (Some(to), Some(from)) if extra.is_some() => Some(crate::cmd::hr_width_cmds::joining(s, photocraft_doc::LayerId(to), photocraft_doc::LayerId(from))),
        _ => None,
    };
    edit_path(s, JOIN, p, "Join", |path| {
        if let Some(extra) = extra {
            path.subpaths.extend(extra.subpaths);
        }
        join(path, sel.as_deref())
    })
}

fn path_cut_at(s: &mut Session, p: &Value) -> Result<Value> {
    let sel = anchors(CUT, p)?.ok_or_else(|| bad(CUT, "missing `anchors`"))?;
    edit_path(s, CUT, p, "Cut Path", |path| cut_at(path, &sel))
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: JOIN,
            label: "Join",
            menu: &[],
            shortcut: None,
            params: r#"{"anchors"?:[[subpath,knot],…], "append"?:path, "appendLayer"?:id of the layer `append` comes from (its stroke widths come along), target as path.addAnchor} (`append`'s subpaths are added first, numbered after the target's; two open end points: connect them; else close the open subpaths holding an anchor, all without `anchors`) → {name,path}"#,
            enabled: has_doc,
            run: path_join,
            journal: true,
        },
        CommandSpec {
            id: CUT,
            label: "Cut Path at Selected Anchor Points",
            menu: &[],
            shortcut: None,
            params: r#"{"anchors":[[subpath,knot],…], target as path.addAnchor} (open end points are skipped) → {name,path}"#,
            enabled: has_doc,
            run: path_cut_at,
            journal: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use photocraft_doc::{Knot, Path, Subpath};

    use super::{cut_at, join};

    fn line(pts: &[(f64, f64)]) -> Subpath {
        let knots = pts.iter().map(|&(x, y)| Knot::corner(x, y)).collect();
        Subpath { closed: false, knots, op: Default::default() }
    }

    #[test]
    fn joins_two_ends_closes_one_and_merges_meeting_points() {
        let mut p = Path { subpaths: vec![line(&[(0.0, 0.0), (10.0, 0.0)]), line(&[(10.0, 0.0), (10.0, 10.0)])], ..Default::default() };
        join(&mut p, Some(&[[0, 1], [1, 0]])).unwrap();
        assert_eq!(p.subpaths.len(), 1, "two subpaths became one");
        assert_eq!(p.subpaths[0].knots.len(), 3, "the meeting ends merged");
        join(&mut p, Some(&[[0, 0], [0, 2]])).unwrap();
        assert!(p.subpaths[0].closed);
        assert!(join(&mut p, None).is_err(), "nothing open is left");
    }

    #[test]
    fn cuts_at_inner_anchors_only() {
        let mut p = Path { subpaths: vec![line(&[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0), (30.0, 0.0)])], ..Default::default() };
        assert!(cut_at(&mut p, &[[0, 0]]).is_err(), "an end point is not cut");
        cut_at(&mut p, &[[0, 1], [0, 2]]).unwrap();
        assert_eq!(p.subpaths.len(), 3);
    }
}
